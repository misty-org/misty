import {
  Activity,
  Bot,
  CircleArrowUp,
  Compass,
  GitBranch,
  HardDrive,
  Laptop,
  LayoutGrid,
  PackageCheck,
  Plug,
  Puzzle,
  Server,
  ShieldCheck,
} from "lucide-react";
import type { ChoiceGroupOption } from "@misty-ui/desktop";
import { hubTabs, type HubTab } from "@misty/agent-kit/extensions/extensionItems";
import { hubSections, isHubSection, type HubPart, type HubSection } from "@shared/lib/hubRoute";

export const hubParts: readonly ChoiceGroupOption<HubPart>[] = [
  { value: "extensions", label: "Extensions", icon: Puzzle },
  { value: "agents", label: "Agents", icon: Bot },
  { value: "permits", label: "Permits", icon: ShieldCheck },
  { value: "devices", label: "Devices", icon: Laptop },
  { value: "storage", label: "Storage", icon: HardDrive },
  { value: "git", label: "Git", icon: GitBranch },
  { value: "server", label: "Server", icon: Server },
  { value: "health", label: "Health", icon: Activity },
];

/** The lists of the Extensions part. The MCP servers are the ones each agent's own files set up. */
export type ExtensionView = HubTab | "servers";

const tabIcons = {
  installed: PackageCheck,
  available: Compass,
  updates: CircleArrowUp,
  all: LayoutGrid,
} as const;

export const extensionViews: readonly ChoiceGroupOption<ExtensionView>[] = [
  ...hubTabs.map((tab) => ({ ...tab, icon: tabIcons[tab.value] })),
  { value: "servers", label: "MCP servers", icon: Plug },
];

export interface HubPlace {
  part: HubPart;
  view: ExtensionView;
  /** The section a link asked for. */
  at?: HubSection;
  /** The one setting in it that a link asked for, by its label. */
  row?: string;
}

const isPart = (value: string | null): value is HubPart =>
  hubParts.some((part) => part.value === value);

/** Where a Hub address points. One from before the Hub had parts opens its list of extensions. */
export function hubPlace(route: string): HubPlace {
  const query = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "");
  const asked = query.get("at") ?? "";
  const at = isHubSection(asked) ? asked : undefined;
  const part = query.get("part");
  const tab = query.get("tab");
  const view = extensionViews.find((item) => item.value === tab)?.value;
  return {
    part: isPart(part) ? part : at ? hubSections[at] : "extensions",
    view: view ?? (tab === "mcp" || at === "mcp-servers" ? "servers" : "installed"),
    at,
    row: query.get("row") || undefined,
  };
}
