import {
  Activity,
  Archive,
  Bell,
  Cpu,
  FileDiff,
  FlaskConical,
  FolderGit2,
  GitBranch,
  GitFork,
  Keyboard,
  KeyRound,
  ListTree,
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
  | "chat"
  | "snap-shot"
  | "labs"
  | "threads"
  | "archived"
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
  chat: { label: "Chat", icon: MessagesSquare, group: "Workspace" },
  threads: { label: "Threads", icon: ListTree, group: "Workspace" },
  archived: { label: "Archived", icon: Archive, group: "Workspace" },
  agents: { label: "Agents", icon: spaceIcons.agents, group: "Automation" },
  engines: { label: "Engines", icon: Cpu, group: "Automation" },
  integrations: { label: "Apps", icon: Plug, group: "Automation" },
  devices: { label: "Devices", icon: Smartphone, group: "Automation" },
  profile: { label: "Profile", icon: UserCircle, group: "Account" },
  security: { label: "Security", icon: Shield, group: "Account" },
  connections: { label: "Connections", icon: Network, group: "Account" },
  access: { label: "Access", icon: KeyRound, group: "Account" },
  maintenance: { label: "Maintenance", icon: Wrench, group: "System" },
  diagnostics: { label: "Diagnostics", icon: Activity, group: "System" },
  labs: { label: "Labs", icon: FlaskConical, group: "System" },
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
  "chat",
  "threads",
  "archived",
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
  "labs",
];

interface SettingsBlock {
  id: SettingsSection;
  area: SettingsArea;
  title?: string;
  owner: SettingOwnership;
  also: readonly SettingsSection[];
}

interface SettingsRegistryEntry extends SettingsBlock {
  Component: ComponentType<SettingsContentProps>;
}

const section = (
  area: SettingsArea,
  id: SettingsSection,
  title: string | undefined,
  options: { owner?: SettingOwnership; also?: readonly SettingsSection[] } = {},
): SettingsBlock => ({
  area,
  id,
  title,
  owner: options.owner ?? "device",
  also: options.also ?? [],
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
  section("appearance", "editor", "Editor & composer"),
  section("git", "source-control", "Source control"),
  section("projects", "projects", undefined, resource),
  section("diffs", "diffs", undefined),
  section("worktrees", "worktrees", undefined),
  section("chat", "chat", undefined),
  section("snap-shot", "snap-shot", undefined),
  section("labs", "labs", undefined, { also: ["beta"] }),
  section("threads", "threads", undefined),
  section("archived", "archived", undefined, resource),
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
  section("agents", "agents-computer-use", "Desktop Copilot"),
  section("agents", "agents-behavior", "Behavior", { also: ["agents-screens"] }),
  section("agents", "agents-permissions", "Limits", resource),
  section("agents", "agents-approvals", "Approvals", resource),
  section("agents", "agents-folders", "Shared folders", resource),
  section("agents", "agents-lending", "Folder grants", resource),
  section("agents", "agents-versions", "Versions"),
  section("agents", "agents-sandbox", "Permissions", {
    also: ["agents-disk"],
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
    if (!ids.includes(entry.id)) continue;
    const Component = lazy(async () => {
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
