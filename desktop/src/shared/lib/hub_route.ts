import { requestOpenRoute } from "./open_route";

export type HubPart = "extensions" | "agents" | "devices" | "server";

/** What used to be in Settings, by the name links knew it by there, and the Hub part that has it now. */
export const hubSections = {
  "mcp-servers": "extensions",
  "connected-apps": "extensions",
  models: "agents",
  "engines-clis": "agents",
  "engines-channels": "agents",
  connections: "devices",
  access: "devices",
  "device-hub": "devices",
  "mobile-pairing": "devices",
  server: "server",
} as const satisfies Record<string, HubPart>;

export type HubSection = keyof typeof hubSections;

export const isHubSection = (value: string): value is HubSection =>
  Object.hasOwn(hubSections, value);

export function hubRoute(part: HubPart, options: { at?: HubSection; tab?: string } = {}): string {
  const query = new URLSearchParams({ part });
  if (options.tab) query.set("tab", options.tab);
  if (options.at) query.set("at", options.at);
  return `/hub?${query}`;
}

export const hubSectionRoute = (section: HubSection) =>
  hubRoute(hubSections[section], { at: section });

/** Where a page of Settings is now, when it moved to the Hub, such as `/settings/engines-clis`. */
export function movedSettingsRoute(route: string): string | undefined {
  const path = route.split(/[?#]/)[0] ?? "";
  const [, page, section = ""] = path.split("/");
  if (page !== "settings") return undefined;
  return isHubSection(section) ? hubSectionRoute(section) : undefined;
}

/** Opens the Hub at one of its sections. */
export const openHubSection = (section: HubSection) => requestOpenRoute(hubSectionRoute(section));
