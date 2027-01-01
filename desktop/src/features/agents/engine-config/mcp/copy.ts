import type { McpConfigEntry } from "./types";

const readonlyReasons: Record<string, string> = {
  unverified_write:
    "This source's switch hasn't been checked against the real CLI, so it's read-only here. Edit the config file to change it.",
  shared_project_file:
    "A shared project .mcp.json: each CLI applies its own rules, so it's read-only here.",
  grok_project_toggle:
    "Grok's project switch also rewrites the user-level disabled_mcp_servers list, so it's read-only here rather than half written.",
  jsonc_readonly:
    "This file is JSONC and has comments a write would drop, so it's read-only here. Edit it in your editor.",
  needs_workspace:
    "Claude keeps this switch per folder (its disabledMcpServers in ~/.claude.json). Choose a folder to change it here.",
};

export function readonlyReasonText(entry: McpConfigEntry): string {
  const code = entry.readonlyReasonCode;
  if (code && readonlyReasons[code]) return readonlyReasons[code];
  return entry.readonlyReason ?? "Read-only";
}

export const copy = {
  reveal: navigator.platform.includes("Mac")
    ? "Reveal in Finder"
    : navigator.platform.includes("Win")
      ? "Reveal in Explorer"
      : "Reveal in file manager",
} as const;
