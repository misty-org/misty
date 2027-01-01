import { requestOpenRoute } from "./openRoute";

export type HubPart =
  | "extensions"
  | "agents"
  | "permits"
  | "devices"
  | "storage"
  | "git"
  | "server"
  | "health";

/** Each section of the Hub, by the name links know it by, and the part that holds it. */
export const hubSections = {
  "mcp-servers": "extensions",
  "connected-apps": "extensions",
  models: "agents",
  "engines-clis": "agents",
  "engines-channels": "agents",
  "agents-buddy": "agents",
  "voice-transcription": "agents",
  "agents-behavior": "agents",
  "agents-reach": "permits",
  "agents-spending": "permits",
  "agents-exceptions": "permits",
  "agents-own-rules": "permits",
  "agents-answers": "permits",
  "agents-outside": "permits",
  "agents-record": "permits",
  "agents-guard": "permits",
  "agents-pages": "permits",
  "agents-permissions": "permits",
  "agents-approvals": "permits",
  "agents-folders": "permits",
  "agents-lending": "permits",
  "agents-sandbox": "permits",
  "bot-controls": "agents",
  connections: "devices",
  access: "devices",
  "mobile-pairing": "devices",
  "device-hub": "devices",
  "files-access": "storage",
  "files-google-drive": "storage",
  "files-onedrive": "storage",
  "files-dropbox": "storage",
  "files-s3": "storage",
  "files-webdav": "storage",
  "files-sftp": "storage",
  "files-versions": "storage",
  "files-backups": "storage",
  "source-control": "git",
  diffs: "git",
  worktrees: "git",
  server: "server",
  maintenance: "health",
  diagnostics: "health",
} as const satisfies Record<string, HubPart>;

export type HubSection = keyof typeof hubSections;

export const isHubSection = (value: string): value is HubSection =>
  Object.hasOwn(hubSections, value);

export function hubRoute(
  part: HubPart,
  options: { at?: HubSection; row?: string; tab?: string } = {},
): string {
  const query = new URLSearchParams({ part });
  if (options.tab) query.set("tab", options.tab);
  if (options.at) query.set("at", options.at);
  if (options.row) query.set("row", options.row);
  return `/hub?${query}`;
}

/** Where a section is. `row` is the label of the one setting to land on. */
export const hubSectionRoute = (section: HubSection, row?: string) =>
  hubRoute(hubSections[section], { at: section, row });

/** Where a page of Settings is now, when it moved to the Hub, such as `/settings/engines-clis`. */
export function movedSettingsRoute(route: string): string | undefined {
  const path = route.split(/[?#]/)[0] ?? "";
  const [, page, section = ""] = path.split("/");
  if (page !== "settings") return undefined;
  return isHubSection(section) ? hubSectionRoute(section) : undefined;
}

/** Opens the Hub at one of its sections. */
export const openHubSection = (section: HubSection, row?: string) =>
  requestOpenRoute(hubSectionRoute(section, row));
