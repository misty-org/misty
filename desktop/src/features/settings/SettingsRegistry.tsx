import { browserAvailable } from "@/shared/platform/os";
import {
  Activity,
  Bell,
  Cpu,
  FileDiff,
  Folder,
  FolderGit2,
  GitBranch,
  GitFork,
  Keyboard,
  KeyRound,
  MessagesSquare,
  Mic,
  Network,
  Palette,
  Plug,
  Scan,
  Shield,
  SlidersHorizontal,
  Smartphone,
  UserCircle,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import { lazy, type ComponentType } from "react";
import { spaceIcons } from "@misty/ui";
import type { SettingOwnership } from "./device-preferences/registry";
import type { SettingsContentProps, SettingsSection } from "./settings_types";

type SettingsArea =
  | "profile"
  | "security"
  | "connections"
  | "access"
  | "general"
  | "notifications"
  | "appearance"
  | "git"
  | "projects"
  | "diffs"
  | "worktrees"
  | "files"
  | "chat"
  | "snap-shot"
  | "voice"
  | "shortcuts"
  | "engines"
  | "maintenance"
  | "diagnostics"
  | "devices"
  | "agents"
  | "integrations";

interface SettingsAreaInfo {
  label: string;
  icon: LucideIcon;
  group: string;
}

export const settingsAreas: Record<SettingsArea, SettingsAreaInfo> = {
  general: { label: "General", icon: SlidersHorizontal, group: "App" },
  appearance: { label: "Appearance", icon: Palette, group: "App" },
  notifications: { label: "Notifications", icon: Bell, group: "App" },
  voice: { label: "Voice", icon: Mic, group: "App" },
  shortcuts: { label: "Shortcuts", icon: Keyboard, group: "App" },
  "snap-shot": { label: "SnapShots", icon: Scan, group: "App" },
  projects: { label: "Projects", icon: FolderGit2, group: "Workspace" },
  git: { label: "Git", icon: GitBranch, group: "Workspace" },
  diffs: { label: "Diffs", icon: FileDiff, group: "Workspace" },
  worktrees: { label: "Worktrees", icon: GitFork, group: "Workspace" },
  files: { label: "Files", icon: Folder, group: "Workspace" },
  chat: { label: "Chat", icon: MessagesSquare, group: "Workspace" },
  agents: { label: "Agents", icon: spaceIcons.agents, group: "Tools" },
  engines: { label: "Engines", icon: Cpu, group: "Tools" },
  integrations: { label: "Apps", icon: Plug, group: "Tools" },
  devices: { label: "Devices", icon: Smartphone, group: "Tools" },
  profile: { label: "Profile", icon: UserCircle, group: "Account" },
  security: { label: "Security", icon: Shield, group: "Account" },
  connections: { label: "Connections", icon: Network, group: "Account" },
  access: { label: "Access", icon: KeyRound, group: "Account" },
  maintenance: { label: "Maintenance", icon: Wrench, group: "System" },
  diagnostics: { label: "Diagnostics", icon: Activity, group: "System" },
};

export const settingsAreaOrder: readonly SettingsArea[] = [
  "general",
  "appearance",
  "notifications",
  "voice",
  "shortcuts",
  "snap-shot",
  "projects",
  "git",
  "diffs",
  "worktrees",
  "files",
  "chat",
  "agents",
  "engines",
  "integrations",
  "devices",
  "profile",
  "security",
  "connections",
  "access",
  "maintenance",
  "diagnostics",
];

interface SettingsBlock {
  id: SettingsSection;
  area: SettingsArea;
  title?: string;
  owner: SettingOwnership;
  also: readonly SettingsSection[];
  builtIn?: () => Promise<{ default: ComponentType<SettingsContentProps> }>;
}

interface SettingsRegistryEntry extends SettingsBlock {
  Component: ComponentType<SettingsContentProps>;
}

const section = (
  area: SettingsArea,
  id: SettingsSection,
  title: string | undefined,
  options: {
    owner?: SettingOwnership;
    also?: readonly SettingsSection[];
    builtIn?: () => Promise<{ default: ComponentType<SettingsContentProps> }>;
  } = {},
): SettingsBlock => ({
  area,
  id,
  title,
  owner: options.owner ?? "device",
  also: options.also ?? [],
  builtIn: options.builtIn,
});

const resource = { owner: "resource" } as const;

const settingsBlocks: readonly SettingsBlock[] = [
  section("profile", "account", "Details", resource),
  section("profile", "status", "Status", resource),
  section("profile", "account-removal", "Account", resource),
  section("security", "sessions", "Sessions", resource),
  section("security", "two-factor", "Two-factor authentication", resource),
  section("security", "password", "Password", resource),
  section("security", "blocked", "Blocked", resource),
  section("security", "website-data", "Storage & cache"),
  section("connections", "connections", undefined, resource),
  section("access", "access", undefined, resource),
  section("general", "general", "Startup", { also: ["menu-bar"] }),
  section("general", "updates", "Updates"),
  section("general", "server", "Connection"),
  section("general", "network", "Network"),
  section("general", "browser", "Browser"),
  section("general", "about", "About Misty"),
  section("general", "open-source-licenses", "Open-source licenses"),
  section("notifications", "notifications", undefined),
  section("appearance", "appearance", "Theme"),
  section("appearance", "display", "Display", { also: ["accessibility"] }),
  section("appearance", "editor", "Editor"),
  section("git", "source-control", "Source control"),
  section("projects", "projects", undefined, resource),
  section("diffs", "diffs", undefined),
  section("worktrees", "worktrees", undefined),
  section("files", "files-access", "This computer", resource),
  section("files", "files-agents", "Agent access", resource),
  section("files", "files-google-drive", "Google Drive", resource),
  section("files", "files-onedrive", "OneDrive", resource),
  section("files", "files-dropbox", "Dropbox", resource),
  section("files", "files-s3", "S3", resource),
  section("files", "files-webdav", "WebDAV", resource),
  section("files", "files-sftp", "SFTP", resource),
  section("files", "files-versions", "Earlier versions"),
  section("files", "files-backups", "Backups", resource),
  section("chat", "chat", undefined),
  section("snap-shot", "snap-shot", undefined),
  section("voice", "voice-audio", "Audio"),
  section("voice", "voice-transcription", "Transcription"),
  section("voice", "voice-video", "Video"),
  section("shortcuts", "shortcuts", undefined),
  section("engines", "models", "Default engine"),
  section("engines", "engines-clis", "Installed", resource),
  section("engines", "engines-channels", "Channels", resource),
  section("maintenance", "maintenance", undefined),
  section("diagnostics", "diagnostics", undefined, resource),
  section("devices", "device-hub", "Device hub", resource),
  section("devices", "mobile-pairing", "Pair phone", resource),
  section("agents", "agents-buddy", "Buddy"),
  section("agents", "agents-behavior", "Behavior"),
  section("agents", "agents-permissions", "Limits", resource),
  section("agents", "agents-approvals", "Approvals", resource),
  section("agents", "agents-folders", "Shared folders", resource),
  section("agents", "agents-lending", "Folder grants", resource),
  section("agents", "agents-sandbox", "Permissions"),
  section("agents", "bot-controls", "Bot controls", {
    owner: "resource",
    builtIn: () => import("./sections/BotControlsSection"),
  }),
  section("integrations", "connected-apps", "Connected apps", resource),
  section("integrations", "mcp-servers", "MCP servers", resource),
];

export const settingsRegistry: SettingsRegistryEntry[] = [];

type SettingsComponents = Partial<Record<SettingsSection, ComponentType<SettingsContentProps>>>;

let sectionsLoad: Promise<SettingsComponents> | undefined;
let loadSections: (() => Promise<SettingsComponents>) | undefined;

export function preloadSettingsSections(): Promise<SettingsComponents | undefined> {
  if (!loadSections) return Promise.resolve(undefined);
  sectionsLoad ??= loadSections().catch((error: unknown) => {
    sectionsLoad = undefined;
    throw error;
  });
  return sectionsLoad;
}

const Missing: ComponentType<SettingsContentProps> = () => null;

export function registerSettingsSections(
  ids: readonly SettingsSection[],
  load: () => Promise<SettingsComponents>,
): void {
  settingsRegistry.length = 0;
  sectionsLoad = undefined;
  loadSections = load;
  for (const entry of settingsBlocks) {
    if (entry.id === "browser" && !browserAvailable()) continue;
    if (!entry.builtIn && !ids.includes(entry.id)) continue;
    const Component = entry.builtIn
      ? lazy(entry.builtIn)
      : lazy(async () => {
          const components = await preloadSettingsSections();
          return { default: components?.[entry.id] ?? Missing };
        });
    settingsRegistry.push({ ...entry, Component });
  }
}

export function settingsPage(id: SettingsSection): SettingsRegistryEntry | undefined {
  return settingsRegistry.find((entry) => entry.id === id || entry.also.includes(id));
}

export function settingsPageTitle(entry: SettingsRegistryEntry): string {
  return settingsAreas[entry.area].label;
}

export function settingsAreaEntry(area: SettingsArea): SettingsRegistryEntry | undefined {
  return settingsRegistry.find((entry) => entry.area === area);
}
