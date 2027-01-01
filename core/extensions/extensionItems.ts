import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@misty/agent-kit/engines/engineNames";

export type HubTab = "installed" | "available" | "updates" | "all";
export type SecurityVerdict = "safe" | "warning" | "blocked";

export const hubTabs: readonly { value: HubTab; label: string }[] = [
  { value: "installed", label: "Installed" },
  { value: "available", label: "Available" },
  { value: "updates", label: "Updates" },
  { value: "all", label: "All" },
];

/** An MCP server or a skill, wherever it was found, and what may use it. */
export interface ExtensionItem {
  id: string;
  name: string;
  kind: "mcp" | "skill" | "builtin";
  source: string;
  description: string;
  version?: string;
  mark?: string;
  installed: boolean;
  builtin?: boolean;
  connected?: boolean;
  securityVerdict?: SecurityVerdict;
  hasUpdate?: boolean;
  updateCommitSha?: string;
  path?: string;
  url?: string;
  commandSummary?: string;
  writable?: boolean;
  enabledEngines: string[];
  /** Empty lets every Bot use it. */
  enabledBots: string[];
}

export function visibleExtensions<Item extends ExtensionItem>(
  items: readonly Item[],
  tab: HubTab,
  query: string,
): Item[] {
  const wanted = query.trim().toLowerCase();
  return items.filter((item) => {
    if (tab === "installed" && !item.installed) return false;
    if (tab === "available" && item.installed) return false;
    if (tab === "updates" && !item.hasUpdate) return false;
    return `${item.name} ${item.source} ${item.description} ${kindLabel(item.kind)}`
      .toLowerCase()
      .includes(wanted);
  });
}

export function kindLabel(kind: ExtensionItem["kind"]): string {
  return kind === "mcp" ? "MCP" : kind === "skill" ? "Skill" : "Built-in";
}

export const verdictBadges = {
  safe: { label: "Safe", tone: "green" },
  warning: { label: "Warning", tone: "amber" },
  blocked: { label: "Blocked", tone: "red" },
} as const;

/** "A, B, and C". React Native has no `Intl.ListFormat`. */
const allOf = (names: readonly string[]) =>
  names.length > 2 ? `${names.slice(0, -1).join(", ")}, and ${names.at(-1)}` : names.join(" and ");

export function extensionFacts(item: ExtensionItem): string {
  const facts = [
    item.builtin ? null : kindLabel(item.kind),
    item.version ? `v${item.version}` : null,
    item.source,
  ];
  if (item.installed && !item.builtin && item.enabledEngines.length > 0) {
    const all = item.enabledEngines.length === OFFERED_ENGINES.length;
    const names = item.enabledEngines.map((id) => ENGINE_NAMES[id as EngineId] ?? id);
    facts.push(`on ${all ? "all engines" : allOf(names)}`);
  }
  return facts.filter(Boolean).join(", ");
}

/** Where it runs, as one thing to show. */
export const extensionPlace = (
  item: ExtensionItem,
): { label: string; value: string } | undefined =>
  item.url
    ? { label: "Address", value: item.url }
    : item.commandSummary
      ? { label: "Command", value: item.commandSummary }
      : item.path
        ? { label: "Path", value: item.path }
        : undefined;

export const extensionCount = (count: number) => `${count} extension${count === 1 ? "" : "s"}`;
