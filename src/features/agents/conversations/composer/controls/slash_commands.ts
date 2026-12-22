import type { EngineCatalog, EngineCatalogItem } from "@/features/agents/engines/engines_api";

export interface ComposerSlashTrigger {
  kind: "slash-command" | "skill";
  query: string;
  rangeStart: number;
  rangeEnd: number;
  atPromptStart: boolean;
}

export interface BuiltInSlashCommand {
  name: string;
  description: string;
  run: () => void;
  /** When false, this built-in is omitted from the menu. */
  available?: boolean;
}

export type SlashMenuItem =
  | {
      id: string;
      type: "slash-command";
      name: string;
      label: string;
      description: string;
      run: () => void;
    }
  | {
      id: string;
      type: "provider-slash-command";
      provider: string;
      command: EngineCatalogItem;
      name: string;
      label: string;
      description: string;
    }
  | {
      id: string;
      type: "skill";
      provider: string;
      skill: EngineCatalogItem;
      name: string;
      label: string;
      description: string;
    };

const BOUNDARY_CHARS = new Set(["-", "_", "/", ":", " "]);

/**
 * Detect a `/` slash command or `$` skill trigger ending at `cursor`. Provider slash commands
 * only activate at the start of the prompt.
 */
export function detectSlashTrigger(text: string, cursor: number): ComposerSlashTrigger | null {
  const safeCursor = Math.max(0, Math.min(cursor, text.length));
  const before = text.slice(0, safeCursor);

  const match = /(^|\s)([/$])([^\s/$]*)$/.exec(before);
  if (!match) return null;

  const prefix = match[1] ?? "";
  const sigil = match[2] as "/" | "$";
  const query = match[3] ?? "";
  const rangeStart = match.index + prefix.length;

  // Ensure the caret isn't inside the middle of a token.
  const nextChar = text[safeCursor];
  if (nextChar !== undefined && !/\s/.test(nextChar)) return null;

  const atPromptStart = text.slice(0, rangeStart).trim().length === 0;
  if (sigil === "$") {
    return { kind: "skill", query, rangeStart, rangeEnd: safeCursor, atPromptStart };
  }

  return { kind: "slash-command", query, rangeStart, rangeEnd: safeCursor, atPromptStart };
}

function normalizeQuery(query: string): string {
  return query.normalize("NFC").trim().toLowerCase().replace(/^\/+/, "");
}

function scoreField(
  value: string,
  query: string,
  bases: [number, number, number, number],
): number | null {
  if (!query) return 0;
  const lower = value.normalize("NFC").toLowerCase();
  if (lower === query) return bases[0];
  if (lower.startsWith(query)) return bases[1];

  const idx = lower.indexOf(query);
  if (idx >= 0) {
    if (idx > 0 && BOUNDARY_CHARS.has(lower[idx - 1] ?? "")) return bases[2];
    return bases[3];
  }

  // Fuzzy subsequence match for primary names only.
  if (bases[0] === 0) {
    let qi = 0;
    for (let i = 0; i < lower.length && qi < query.length; i++) {
      if (lower[i] === query[qi]) qi++;
    }
    if (qi === query.length) return 100 + lower.length - query.length;
  }

  return null;
}

function scoreItem(item: SlashMenuItem, rawQuery: string): number | null {
  const query = normalizeQuery(rawQuery);
  if (!query) return 0;

  if (item.type === "skill") {
    if (query === "skill") return 0;
    const skillQuery = query.startsWith("skill:") ? query.slice("skill:".length) : query;
    if (!skillQuery) return 0;
    const nameScore = scoreField(item.name, skillQuery, [0, 2, 4, 6]);
    const descScore = scoreField(item.description, skillQuery, [20, 22, 24, 26]);
    const best = Math.min(
      nameScore ?? Number.POSITIVE_INFINITY,
      descScore ?? Number.POSITIVE_INFINITY,
    );
    if (Number.isFinite(best)) return best;
    return "skill".startsWith(query) ? Number.MAX_SAFE_INTEGER : null;
  }

  const nameScore = scoreField(item.name, query, [0, 2, 4, 6]);
  const descScore = scoreField(item.description, query, [20, 22, 24, 26]);
  const best = Math.min(
    nameScore ?? Number.POSITIVE_INFINITY,
    descScore ?? Number.POSITIVE_INFINITY,
  );
  return Number.isFinite(best) ? best : null;
}

function typeOrder(type: SlashMenuItem["type"]): number {
  if (type === "slash-command") return 0;
  if (type === "provider-slash-command") return 1;
  return 2;
}

/**
 * Build, filter, rank, and deduplicate composer slash/skill items in this order: built-in app
 * commands -> provider slash commands -> skills.
 */
export function buildSlashMenuItems(input: {
  trigger: ComposerSlashTrigger;
  provider: string;
  catalog: EngineCatalog;
  builtIn?: readonly BuiltInSlashCommand[];
}): SlashMenuItem[] {
  const { trigger, provider, catalog, builtIn = [] } = input;

  if (trigger.kind === "skill") {
    const skills: SlashMenuItem[] = catalog.skills.map((skill) => ({
      id: `skill:${provider}:${skill.name}`,
      type: "skill",
      provider,
      skill,
      name: skill.name,
      label: `$${skill.name}`,
      description: skill.description || skill.argumentHint || "Run skill",
    }));
    return rankAndDedupe(skills, trigger.query);
  }

  const activeBuiltIns = builtIn.filter((cmd) => cmd.available !== false);
  const builtInNames = new Set(activeBuiltIns.map((cmd) => cmd.name.toLowerCase()));

  const builtInItems: SlashMenuItem[] = activeBuiltIns.map((cmd) => ({
    id: `slash:${cmd.name}`,
    type: "slash-command",
    name: cmd.name,
    label: `/${cmd.name}`,
    description: cmd.description,
    run: cmd.run,
  }));

  // Provider commands only show at prompt start. Built-ins with the same name (e.g. /clear) take
  // precedence over provider commands.
  const providerItems: SlashMenuItem[] = trigger.atPromptStart
    ? catalog.commands
        .filter((cmd) => !builtInNames.has(cmd.name.toLowerCase()))
        .map((command) => ({
          id: `provider-slash-command:${provider}:${command.name}`,
          type: "provider-slash-command",
          provider,
          command,
          name: command.name,
          label: `/${command.name}`,
          description: command.description || command.argumentHint || "Run provider command",
        }))
    : [];

  const skillItems: SlashMenuItem[] = catalog.skills.map((skill) => ({
    id: `skill:${provider}:${skill.name}`,
    type: "skill",
    provider,
    skill,
    name: skill.name,
    label: `/skill:${skill.name}`,
    description: skill.description || skill.argumentHint || "Run skill",
  }));

  return rankAndDedupe([...builtInItems, ...providerItems, ...skillItems], trigger.query);
}

function rankAndDedupe(items: readonly SlashMenuItem[], query: string): SlashMenuItem[] {
  const normalized = normalizeQuery(query);
  const ranked: Array<{ item: SlashMenuItem; score: number; tie: string }> = [];

  for (const item of items) {
    const score = normalized ? scoreItem(item, normalized) : 0;
    if (score === null) continue;
    ranked.push({
      item,
      score,
      tie: `${typeOrder(item.type)}\0${item.name.toLowerCase()}`,
    });
  }

  if (normalized) {
    ranked.sort((a, b) => a.score - b.score || a.tie.localeCompare(b.tie));
  }

  const seen = new Set<string>();
  const result: SlashMenuItem[] = [];
  for (const entry of ranked) {
    if (seen.has(entry.item.id)) continue;
    seen.add(entry.item.id);
    result.push(entry.item);
  }
  return result;
}

/**
 * Replace the active trigger span with the chosen command/skill insert string.
 */
export function applySlashSelection(
  text: string,
  trigger: ComposerSlashTrigger,
  item: Exclude<SlashMenuItem, { type: "slash-command" }>,
): { text: string; cursor: number } {
  const rawInsert =
    item.type === "provider-slash-command"
      ? item.command.insert || `/${item.command.name} `
      : item.skill.insert ||
        (trigger.kind === "skill" ? `$${item.skill.name} ` : `/${item.skill.name} `);
  const insert = rawInsert.endsWith(" ") ? rawInsert : `${rawInsert} `;
  const nextText = text.slice(0, trigger.rangeStart) + insert + text.slice(trigger.rangeEnd);
  return { text: nextText, cursor: trigger.rangeStart + insert.length };
}
