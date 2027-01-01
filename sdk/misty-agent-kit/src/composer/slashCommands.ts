import { engineName } from "../engines/engineNames";
import type { ListedCommand } from "./chatCommands";
import type { EngineCatalog, EngineCatalogItem } from "./engineCatalogTypes";
import { WORKFLOW_BUILT_IN_SLASH_COMMANDS } from "./workflowSkills";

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
  /** Runs right away. `rest` is what else the box holds once the command is taken out of it. */
  run?: (rest?: string) => void;
  /** When set, selecting this built-in inserts text into the draft instead of running immediately. */
  insert?: string;
  /** When true, this built-in only activates at the start of a message. */
  promptStartOnly?: boolean;
  /** When false, this built-in is omitted from the menu. */
  available?: boolean;
  /** An agent's own command with this name is listed too, as Misty's means something else. */
  besidesAgents?: boolean;
}

/** Misty's commands for a menu that writes them into the message, for a device without their screens. */
export const typedCommands = (listed: readonly ListedCommand[]): BuiltInSlashCommand[] =>
  listed
    .filter(({ doneBy }) => doneBy !== "screen")
    .map(({ name, about, doneBy }) => ({
      name,
      description: about,
      insert: `/${name} `,
      promptStartOnly: true,
      besidesAgents: doneBy !== "agent",
    }));

export type SlashMenuItem =
  | {
      id: string;
      type: "slash-command";
      name: string;
      label: string;
      description: string;
      run?: (rest?: string) => void;
      insert?: string;
      disabled?: boolean;
      disabledReason?: string;
    }
  | {
      id: string;
      type: "provider-slash-command";
      provider: string;
      command: EngineCatalogItem;
      name: string;
      label: string;
      description: string;
      disabled?: boolean;
      disabledReason?: string;
    }
  | {
      id: string;
      type: "skill";
      provider: string;
      skill: EngineCatalogItem;
      name: string;
      label: string;
      description: string;
      disabled?: boolean;
      disabledReason?: string;
    };

export const PROMPT_START_ONLY_REASON = "Only allowed at the start of the message";

/** Built-in Misty composer commands offered alongside provider commands and skills. */
export const MISTY_BUILT_IN_SLASH_COMMANDS: readonly BuiltInSlashCommand[] = [
  {
    name: "btw",
    description: "Ask a quick side question in a forked conversation without interrupting",
    insert: "/btw ",
    promptStartOnly: true,
  },
  {
    name: "side",
    description: "Start a side conversation forked from this chat",
    insert: "/side ",
    promptStartOnly: true,
  },
  ...WORKFLOW_BUILT_IN_SLASH_COMMANDS,
];

const BOUNDARY_CHARS = new Set(["-", "_", "/", ":", " "]);

/**
 * Detect a `/` slash command or `$` skill trigger ending at `cursor`, either at the start of the
 * message or after whitespace (allowing several commands and skills in one message).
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

function typeOrder(type: SlashMenuItem["type"], skillFirst: boolean): number {
  if (skillFirst) {
    if (type === "skill") return 0;
    if (type === "slash-command") return 1;
    return 2;
  }
  if (type === "slash-command") return 0;
  if (type === "provider-slash-command") return 1;
  return 2;
}

/**
 * Build, filter, rank, and deduplicate composer slash/skill items in this order: built-in app
 * commands -> provider slash commands -> skills (or skills first when triggered with `$`).
 */
export function buildSlashMenuItems(input: {
  trigger: ComposerSlashTrigger;
  provider: string;
  catalog: EngineCatalog;
  builtIn?: readonly BuiltInSlashCommand[];
  /** Include Misty's built-in commands (such as `/btw` and `/side`). */
  includeMistyBuiltIns?: boolean;
  /** Keep prompt-start-only commands visible as disabled rows when typing mid-message. */
  showDisabledProviderCommands?: boolean;
  /** Include commands alongside skills when triggered with `$`. */
  includeCommandsWithDollar?: boolean;
}): SlashMenuItem[] {
  const {
    trigger,
    provider,
    catalog,
    builtIn = [],
    includeMistyBuiltIns = false,
    showDisabledProviderCommands = false,
    includeCommandsWithDollar = false,
  } = input;

  const isDollar = trigger.kind === "skill";
  const skillLabel = (name: string) => (isDollar ? `$${name}` : `/skill:${name}`);

  const makeSkillItem = (skill: EngineCatalogItem): SlashMenuItem => ({
    id: `skill:${provider}:${skill.name}`,
    type: "skill",
    provider,
    skill,
    name: skill.name,
    label: skillLabel(skill.name),
    description: skill.description || skill.argumentHint || "Run skill",
  });

  if (isDollar && !includeCommandsWithDollar) {
    return rankAndDedupe(catalog.skills.map(makeSkillItem), trigger.query, true);
  }

  const combinedBuiltIns = includeMistyBuiltIns
    ? [...builtIn, ...MISTY_BUILT_IN_SLASH_COMMANDS]
    : [...builtIn];
  const seenBuiltIns = new Set<string>();
  const activeBuiltIns: BuiltInSlashCommand[] = [];
  for (const cmd of combinedBuiltIns) {
    if (cmd.available === false) continue;
    const key = cmd.name.toLowerCase();
    if (seenBuiltIns.has(key)) continue;
    seenBuiltIns.add(key);
    activeBuiltIns.push(cmd);
  }
  const builtInNames = new Set(activeBuiltIns.map((cmd) => cmd.name.toLowerCase()));
  const sharedNames = new Set(
    activeBuiltIns.flatMap((cmd) => (cmd.besidesAgents ? cmd.name.toLowerCase() : [])),
  );

  const builtInItems: SlashMenuItem[] = activeBuiltIns.flatMap((cmd): SlashMenuItem[] => {
    const startBlocked = Boolean(cmd.promptStartOnly && !trigger.atPromptStart);
    if (startBlocked && !showDisabledProviderCommands) return [];
    return [
      {
        id: `slash:${cmd.name}`,
        type: "slash-command",
        name: cmd.name,
        label: `/${cmd.name}`,
        description: cmd.description,
        run: cmd.run,
        insert: cmd.insert,
        ...(startBlocked ? { disabled: true, disabledReason: PROMPT_START_ONLY_REASON } : {}),
      },
    ];
  });
  const builtInItemNames = new Set(builtInItems.map((item) => item.name.toLowerCase()));

  // Built-ins (including Misty workflow skills) take precedence over duplicate catalog skills with the same name.
  const skillItems: SlashMenuItem[] = catalog.skills
    .filter((skill) => !builtInItemNames.has(skill.name.toLowerCase()))
    .map(makeSkillItem);

  // Provider commands only run at prompt start. Mid-message they are omitted unless the caller asks
  // to display them disabled with an explanation. Built-ins with the same name take precedence, and `/<agent>:name`
  // reaches the agent's own.
  const providerItems: SlashMenuItem[] =
    trigger.atPromptStart || showDisabledProviderCommands
      ? catalog.commands
          .filter((cmd) => {
            const name = cmd.name.toLowerCase();
            return !builtInNames.has(name) || sharedNames.has(name);
          })
          .map((cmd) => {
            if (!sharedNames.has(cmd.name.toLowerCase())) return cmd;
            const insert = (cmd.insert || `/${cmd.name} `).replace(/^\//, `/${provider}:`);
            const about = cmd.description || cmd.argumentHint || "Run provider command";
            return { ...cmd, insert, description: `${engineName(provider)}: ${about}` };
          })
          .map((command) => ({
            id: `provider-slash-command:${provider}:${command.name}`,
            type: "provider-slash-command" as const,
            provider,
            command,
            name: command.name,
            label: `/${command.name}`,
            description: command.description || command.argumentHint || "Run provider command",
            ...(!trigger.atPromptStart
              ? { disabled: true, disabledReason: PROMPT_START_ONLY_REASON }
              : {}),
          }))
      : [];

  const ordered = isDollar
    ? [...skillItems, ...builtInItems, ...providerItems]
    : [...builtInItems, ...providerItems, ...skillItems];

  return rankAndDedupe(ordered, trigger.query, isDollar);
}

function rankAndDedupe(
  items: readonly SlashMenuItem[],
  query: string,
  skillFirst: boolean,
): SlashMenuItem[] {
  const normalized = normalizeQuery(query);
  const ranked: Array<{ item: SlashMenuItem; disabled: number; score: number; tie: string }> = [];

  for (const item of items) {
    const score = normalized ? scoreItem(item, normalized) : 0;
    if (score === null) continue;
    ranked.push({
      item,
      disabled: item.disabled ? 1 : 0,
      score,
      tie: `${typeOrder(item.type, skillFirst)}\0${item.name.toLowerCase()}`,
    });
  }

  if (normalized) {
    ranked.sort(
      (a, b) => a.disabled - b.disabled || a.score - b.score || a.tie.localeCompare(b.tie),
    );
  } else {
    ranked.sort((a, b) => a.disabled - b.disabled);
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
  item: SlashMenuItem,
): { text: string; cursor: number } {
  const rawInsert =
    item.type === "slash-command"
      ? item.insert || `/${item.name} `
      : item.type === "provider-slash-command"
        ? item.command.insert || `/${item.command.name} `
        : item.skill.insert ||
          (trigger.kind === "skill" ? `$${item.skill.name} ` : `/${item.skill.name} `);
  const insert = rawInsert.endsWith(" ") ? rawInsert : `${rawInsert} `;
  const nextText = text.slice(0, trigger.rangeStart) + insert + text.slice(trigger.rangeEnd);
  return { text: nextText, cursor: trigger.rangeStart + insert.length };
}
