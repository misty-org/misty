import { Pressable, Surface, Text } from "@misty/ui";
import { settingSearchEntries } from "@/features/settings/device-preferences/registry";
import {
  settingsAreaEntry,
  settingsAreas,
  settingsAreaOrder,
  settingsPage,
  settingsPageTitle,
} from "@/features/settings/SettingsRegistry";
import { preferencesWithoutRows } from "@/features/settings/settings_routing";
import type { SettingsSection } from "@/features/settings/settings_types";

export interface SettingsSearchResult {
  key: string;
  label: string;
  page: SettingsSection;
  focus: string;
}

interface SettingsCatalogEntry {
  key: string;
  label: string;
  page: SettingsSection;
  focus: string;
  keywords: readonly string[];
}

const settingsCatalog: readonly SettingsCatalogEntry[] = [
  {
    key: "profile.username",
    label: "Username",
    page: "account",
    focus: "Username",
    keywords: ["profile", "name", "handle", "avatar", "banner", "picture"],
  },
  {
    key: "profile.status",
    label: "Status",
    page: "status",
    focus: "",
    keywords: ["online", "invisible", "custom status", "presence"],
  },
  {
    key: "profile.export",
    label: "Export my data",
    page: "account-removal",
    focus: "Export my data",
    keywords: ["download", "archive", "backup", "account"],
  },
  {
    key: "profile.sign_out",
    label: "Sign out",
    page: "account-removal",
    focus: "Sign out",
    keywords: ["logout", "log out", "account"],
  },
  {
    key: "profile.delete",
    label: "Delete account",
    page: "account-removal",
    focus: "Delete account",
    keywords: ["remove", "close account"],
  },
  {
    key: "security.sessions",
    label: "Sessions",
    page: "sessions",
    focus: "",
    keywords: ["sessions", "devices", "sign out", "signed in", "cli login"],
  },
  {
    key: "security.two_factor",
    label: "Two-factor authentication",
    page: "two-factor",
    focus: "",
    keywords: ["2fa", "totp", "authenticator", "backup codes", "security"],
  },
  {
    key: "security.password",
    label: "Password",
    page: "password",
    focus: "Password",
    keywords: ["change password", "reset", "security"],
  },
  {
    key: "security.blocked",
    label: "Blocked users",
    page: "blocked",
    focus: "",
    keywords: ["unblock", "privacy", "mute"],
  },
  {
    key: "security.browser_data",
    label: "Browser data",
    page: "website-data",
    focus: "Browser data",
    keywords: ["cookies", "cache", "clear", "website", "storage", "privacy"],
  },
  {
    key: "security.local_cache",
    label: "Local cache",
    page: "website-data",
    focus: "Local cache",
    keywords: ["clear cache", "storage", "reset"],
  },
  {
    key: "general.menu_bar",
    label: "Show the menu bar icon",
    page: "general",
    focus: "Show the menu bar icon",
    keywords: ["tray", "system tray", "dock", "quit"],
  },
  {
    key: "general.version",
    label: "Check for updates",
    page: "updates",
    focus: "Version",
    keywords: ["update", "version", "release"],
  },
  {
    key: "general.server",
    label: "Misty server",
    page: "server",
    focus: "Misty server",
    keywords: ["connection", "cloud", "self-hosted", "host"],
  },
  {
    key: "general.proxy",
    label: "Proxy",
    page: "network",
    focus: "",
    keywords: ["http", "https", "socks5", "network", "vpn"],
  },
  {
    key: "general.crash_log",
    label: "Crash log",
    page: "diagnostics",
    focus: "",
    keywords: ["diagnostics", "logs", "debug", "support"],
  },
  {
    key: "notifications.dnd",
    label: "Do not disturb",
    page: "notifications",
    focus: "Do not disturb",
    keywords: ["focus", "silence", "mute", "quiet"],
  },
  {
    key: "notifications.spaces",
    label: "Space messages",
    page: "notifications",
    focus: "Space messages",
    keywords: ["mentions", "alerts", "chat"],
  },
  {
    key: "notifications.sound",
    label: "Message sound",
    page: "notifications",
    focus: "Message sound",
    keywords: ["audio", "chime", "ping"],
  },
  {
    key: "notifications.previews",
    label: "Sound previews",
    page: "notifications",
    focus: "Sound previews",
    keywords: [
      "preview sounds",
      "play",
      "listen",
      "calls",
      "messages",
      "agent alerts",
      "microphone",
      "mute",
      "unmute",
      "join",
      "leave",
      "agent finished",
      "agent needs input",
    ],
  },
  {
    key: "notifications.badge",
    label: "Count on the app icon",
    page: "notifications",
    focus: "Count on the app icon",
    keywords: ["badge", "unread", "dock"],
  },
  {
    key: "notifications.tasks",
    label: "Tasks given to you",
    page: "notifications",
    focus: "Tasks given to you",
    keywords: ["assigned", "project", "todo"],
  },
  {
    key: "notifications.due",
    label: "Due date reminders",
    page: "notifications",
    focus: "Due date reminders",
    keywords: ["deadline", "tasks", "reminder"],
  },
  {
    key: "appearance.content_background",
    label: "Content background",
    page: "appearance",
    focus: "Content background",
    keywords: [
      "wallpaper",
      "background",
      "image",
      "video",
      "opacity",
      "rice",
      "backdrop",
      "idle",
      "pause",
      "battery",
      "screensaver",
    ],
  },
  {
    key: "appearance.word_wrap",
    label: "Word wrap",
    page: "editor",
    focus: "Word wrap",
    keywords: ["code editor", "files", "wrap lines"],
  },
  {
    key: "appearance.composer_vim",
    label: "Vim mode in composer",
    page: "editor",
    focus: "Vim mode in composer",
    keywords: ["vim", "keybindings", "composer", "chat"],
  },
  {
    key: "voice.microphone",
    label: "Microphone",
    page: "voice-audio",
    focus: "Microphone",
    keywords: ["mic", "audio", "input", "voice", "call"],
  },
  {
    key: "voice.speaker",
    label: "Speaker",
    page: "voice-audio",
    focus: "Speaker",
    keywords: ["headphones", "output", "audio", "voice", "call"],
  },
  {
    key: "voice.noise",
    label: "Noise reduction",
    page: "voice-audio",
    focus: "Noise reduction",
    keywords: ["noise suppression", "background", "mic", "audio", "call"],
  },
  {
    key: "voice.camera",
    label: "Camera",
    page: "voice-video",
    focus: "Camera",
    keywords: ["webcam", "video", "call"],
  },
  {
    key: "engines.installed",
    label: "Installed engines",
    page: "engines-clis",
    focus: "",
    keywords: ["claude", "codex", "grok", "antigravity", "cli", "sign in"],
  },
  {
    key: "engines.channels",
    label: "Channels & providers",
    page: "engines-channels",
    focus: "",
    keywords: ["api key", "provider", "custom models", "base url", "codex home"],
  },
  {
    key: "agents.pace",
    label: "Agent pace in documents",
    page: "agents-behavior",
    focus: "Agent pace in documents",
    keywords: ["fast forward", "natural", "speed", "streaming", "docs"],
  },
  {
    key: "agents.keep_awake",
    label: "Keep device awake",
    page: "agents-behavior",
    focus: "",
    keywords: ["sleep", "power", "screen", "runs"],
  },
  {
    key: "agents.payments_ask",
    label: "Ask before paying",
    page: "agents-permissions",
    focus: "Ask before paying",
    keywords: ["billing", "purchase", "auto", "limits"],
  },
  {
    key: "agents.app_actions_ask",
    label: "Ask before connected app actions",
    page: "agents-permissions",
    focus: "Ask before connected app actions",
    keywords: ["confirm", "connected apps", "send", "post", "delete"],
  },
  {
    key: "agents.blocked_sites",
    label: "Blocked sites",
    page: "agents-permissions",
    focus: "",
    keywords: ["domains", "browser", "deny", "limits"],
  },
  {
    key: "agents.approvals",
    label: "Remembered approvals",
    page: "agents-approvals",
    focus: "",
    keywords: ["grants", "revoke", "permissions"],
  },
  {
    key: "agents.shared_folders",
    label: "Shared folders",
    page: "agents-folders",
    focus: "",
    keywords: ["files", "directory", "workspace"],
  },
  {
    key: "agents.folder_grants",
    label: "Folder grants",
    page: "agents-lending",
    focus: "",
    keywords: ["files", "read", "write", "access"],
  },
  {
    key: "agents.versions",
    label: "File versions",
    page: "agents-versions",
    focus: "",
    keywords: ["history", "storage", "limit", "backup"],
  },
  {
    key: "agents.sandbox",
    label: "Sandbox permissions",
    page: "agents-sandbox",
    focus: "",
    keywords: ["downloads", "desktop control", "delete files", "trash"],
  },
  {
    key: "agents.computer_use",
    label: "Device use",
    page: "agents-sandbox",
    focus: "",
    keywords: ["screen recording", "accessibility", "macos", "screen control"],
  },
  {
    key: "integrations.connected_apps",
    label: "Connected apps",
    page: "connected-apps",
    focus: "",
    keywords: ["oauth", "connectors", "integrations", "apps"],
  },
  {
    key: "integrations.mcp",
    label: "MCP servers",
    page: "mcp-servers",
    focus: "",
    keywords: ["mcp", "tools", "stdio", "http", "config"],
  },
];

export function searchSettings(query: string): SettingsSearchResult[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const rows = settingSearchEntries
    .filter((d) => !preferencesWithoutRows.has(d.id) && settingsPage(d.page as SettingsSection))
    .filter((d) =>
      `${d.label} ${d.id} ${d.page} ${d.keywords?.join(" ") ?? ""}`.toLowerCase().includes(needle),
    )
    .map((d) => ({
      key: d.id,
      label: d.label,
      page: d.page as SettingsSection,
      focus: d.label,
    }));
  const catalog = settingsCatalog
    .filter((item) => settingsPage(item.page))
    .filter((item) =>
      `${item.label} ${item.page} ${item.keywords.join(" ")}`.toLowerCase().includes(needle),
    )
    .map(({ key, label, page, focus }) => ({ key, label, page, focus }));
  const pages = settingsAreaOrder
    .filter((area) => settingsAreas[area].label.toLowerCase().includes(needle))
    .flatMap((area) => {
      const entry = settingsAreaEntry(area);
      return entry
        ? [{ key: `page:${entry.id}`, label: settingsAreas[area].label, page: entry.id, focus: "" }]
        : [];
    });
  return [...pages, ...rows, ...catalog];
}

function Highlighted({ text, query }: { text: string; query: string }) {
  const at = text.toLowerCase().indexOf(query.trim().toLowerCase());
  if (at < 0 || !query.trim()) return <>{text}</>;
  const end = at + query.trim().length;
  return (
    <>
      {text.slice(0, at)}
      <Surface as="mark" tone="active" className="rounded-sm">
        <Text bare tone="bright">
          {text.slice(at, end)}
        </Text>
      </Surface>
      {text.slice(end)}
    </>
  );
}

export function SettingsSearchResults(props: {
  query: string;
  results: SettingsSearchResult[];
  onSelect: (result: SettingsSearchResult) => void;
}) {
  return (
    <div
      aria-label="Settings search results"
      className="misty-scrollbar grid min-h-0 flex-1 content-start gap-1 overflow-y-auto px-3 [scrollbar-gutter:stable]"
    >
      {props.results.map((result) => {
        const page = settingsPage(result.page)!;
        return (
          <Pressable
            key={result.key}
            wash="control"
            className="grid gap-0.5 rounded-md px-2.5 py-1.5 text-left"
            onClick={() => props.onSelect(result)}
          >
            <Text size="control" tone="default" full={result.label}>
              <Highlighted text={result.label} query={props.query} />
            </Text>
            {result.focus || result.label !== settingsPageTitle(page) ? (
              <Text size="meta" tone="muted">
                {settingsPageTitle(page)}
              </Text>
            ) : null}
          </Pressable>
        );
      })}
      {!props.results.length ? (
        <Text as="p" size="meta" tone="muted" className="px-2.5 py-1.5">
          No settings match “{props.query.trim()}”
        </Text>
      ) : null}
    </div>
  );
}
