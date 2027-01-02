import type { DeviceSection } from "@shared/lib/devicesDialog";
import type { HubSection } from "@shared/lib/hubRoute";

interface HubCatalogEntry {
  key: string;
  label: string;
  section: HubSection | DeviceSection | "server";
  keywords: readonly string[];
}

/** What a search in Settings finds in the Hub. */
export const hubCatalog: readonly HubCatalogEntry[] = [
  {
    key: "engines.default",
    label: "Default engine",
    section: "models",
    keywords: ["engine", "AI", "default", "Claude Code", "Codex", "models"],
  },
  {
    key: "engines.installed",
    label: "Installed engines",
    section: "engines-clis",
    keywords: ["claude", "codex", "grok", "antigravity", "gemini", "cli", "sign in", "agents"],
  },
  {
    key: "engines.channels",
    label: "Channels and providers",
    section: "engines-channels",
    keywords: ["api key", "provider", "custom models", "base url", "codex home"],
  },
  {
    key: "permits.reach",
    label: "Where agents may go",
    section: "agents-reach",
    keywords: [
      "permits",
      "websites",
      "screen",
      "terminals",
      "signed-in tabs",
      "other computers",
      "mcp",
      "localhost",
    ],
  },
  {
    key: "permits.spending",
    label: "Spending limit",
    section: "agents-spending",
    keywords: ["permits", "payments", "buy", "purchase", "ask before paying", "money", "currency"],
  },
  {
    key: "permits.exceptions",
    label: "Exceptions for one agent, project, chat or Bot",
    section: "agents-exceptions",
    keywords: ["permits", "stricter"],
  },
  {
    key: "permits.own_rules",
    label: "Agents' own rules",
    section: "agents-own-rules",
    keywords: ["permits", "claude code", "codex", "allow", "deny"],
  },
  {
    key: "permits.answers",
    label: "What you allowed for longer",
    section: "agents-answers",
    keywords: ["permits", "always allow", "take back", "approvals"],
  },
  {
    key: "permits.outside",
    label: "Agents from outside Misty",
    section: "agents-outside",
    keywords: ["permits", "terminal", "folder", "claude code", "codex"],
  },
  {
    key: "permits.record",
    label: "What agents did",
    section: "agents-record",
    keywords: ["permits", "history", "log", "refused"],
  },
  {
    key: "permits.guard",
    label: "Always ask first",
    section: "agents-guard",
    keywords: ["permits", "guard", "nah", "destructive commands", "git reset", "force push"],
  },
  {
    key: "permits.pages",
    label: "What agents may do on each page",
    section: "agents-pages",
    keywords: ["permits", "agent rules", "read", "change", "share outside"],
  },
  {
    key: "integrations.mcp",
    label: "MCP servers",
    section: "mcp-servers",
    keywords: ["mcp", "tools", "stdio", "http", "config", "1Password", "secrets", "vault"],
  },
  {
    key: "integrations.connected_apps",
    label: "Connected apps",
    section: "connected-apps",
    keywords: ["integrations", "apps", "connected apps"],
  },
  {
    key: "connections.devices",
    label: "Your devices",
    section: "connections",
    keywords: [
      "connected computers",
      "connections",
      "remote host",
      "environments",
      "paired computers",
      "terminal readiness",
      "Terminal",
      "relay",
      "device trust",
      "device confirmation",
      "remove device",
      "account recovery",
      "backup code",
      "SSH servers",
    ],
  },
  {
    key: "access.remote",
    label: "Remote access",
    section: "access",
    keywords: ["access", "control log", "allow control"],
  },
  {
    key: "devices.hub",
    label: "Simulators",
    section: "device-hub",
    keywords: [
      "device hub",
      "simulator",
      "emulator",
      "Android",
      "iOS",
      "adb",
      "Xcode",
      "screenshot",
    ],
  },
  {
    key: "devices.mobile_pairing",
    label: "Pair phone",
    section: "mobile-pairing",
    keywords: ["mobile", "phone", "iOS", "Android", "QR", "pair", "companion", "device"],
  },
  {
    key: "hub.storage",
    label: "Storage",
    section: "files-access",
    keywords: ["files", "cloud storage", "connected storage"],
  },
  {
    key: "hub.git",
    label: "Git",
    section: "source-control",
    keywords: ["repositories", "source control"],
  },
  {
    key: "hub.health",
    label: "Health",
    section: "maintenance",
    keywords: ["maintenance", "diagnostics"],
  },
  {
    key: "general.server",
    label: "Misty server",
    section: "server",
    keywords: ["connection", "cloud", "self-hosted", "own server", "host", "backup", "health"],
  },
];
