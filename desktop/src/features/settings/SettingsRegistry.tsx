import { browserAvailable } from "@/shared/platform/os";
import {
  Activity,
  Bell,
  GitBranch,
  HardDrive,
  Keyboard,
  MessagesSquare,
  Mic,
  Palette,
  Scan,
  Shield,
  SlidersHorizontal,
  UserCircle,
  type LucideIcon,
} from "lucide-react";
import { lazy, type ComponentType } from "react";
import { spaceIcons } from "@misty/ui";
import type { SettingOwnership } from "./device-preferences/registry";
import type { SettingsContentProps, SettingsSection } from "./settings_types";

/** The parts of the Hub that are made of settings blocks. */
export type HubSettingsArea = "agents" | "storage" | "git" | "health";

export type SettingsArea =
  | "profile"
  | "security"
  | "general"
  | "notifications"
  | "appearance"
  | "chat"
  | "snap-shot"
  | "voice"
  | "shortcuts"
  | HubSettingsArea;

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
  chat: { label: "Chat", icon: MessagesSquare, group: "App" },
  profile: { label: "Profile", icon: UserCircle, group: "Account" },
  security: { label: "Security", icon: Shield, group: "Account" },
  agents: { label: "Agents", icon: spaceIcons.agents, group: "Hub" },
  storage: { label: "Storage", icon: HardDrive, group: "Hub" },
  git: { label: "Git", icon: GitBranch, group: "Hub" },
  health: { label: "Health", icon: Activity, group: "Hub" },
};

/** The pages of Settings. What each computer can do and is set up with is in the Hub. */
export const settingsAreaOrder: readonly SettingsArea[] = [
  "general",
  "appearance",
  "notifications",
  "voice",
  "shortcuts",
  "snap-shot",
  "chat",
  "profile",
  "security",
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
  section("general", "general", "Startup", { also: ["menu-bar"] }),
  section("general", "updates", "Updates"),
  section("general", "network", "Network"),
  section("general", "browser", "Browser"),
  section("general", "about", "About Misty"),
  section("general", "open-source-licenses", "Open-source licenses"),
  section("notifications", "notifications", undefined),
  section("appearance", "appearance", "Theme"),
  section("appearance", "display", "Display", { also: ["accessibility"] }),
  section("git", "source-control", "Source control"),
  section("git", "diffs", "Diffs"),
  section("git", "worktrees", undefined),
  section("storage", "files-access", "This computer", resource),
  section("storage", "files-google-drive", "Google Drive", resource),
  section("storage", "files-onedrive", "OneDrive", resource),
  section("storage", "files-dropbox", "Dropbox", resource),
  section("storage", "files-s3", "S3", resource),
  section("storage", "files-webdav", "WebDAV", resource),
  section("storage", "files-sftp", "SFTP", resource),
  section("storage", "files-versions", "Earlier versions"),
  section("storage", "files-backups", "Backups", resource),
  section("chat", "chat", undefined),
  section("snap-shot", "snap-shot", undefined),
  section("voice", "voice-audio", "Audio"),
  section("voice", "voice-video", "Video"),
  section("shortcuts", "shortcuts", undefined),
  section("health", "maintenance", undefined),
  section("health", "diagnostics", undefined, resource),
  section("agents", "agents-buddy", "Buddy"),
  section("agents", "voice-transcription", "Speech"),
  section("agents", "agents-behavior", undefined),
  section("agents", "agents-permissions", "Limits", resource),
  section("agents", "agents-approvals", "Approvals", resource),
  section("agents", "agents-folders", "Shared folders", resource),
  section("agents", "agents-lending", "Folder grants", resource),
  section("agents", "agents-sandbox", undefined),
  section("agents", "bot-controls", "Bot controls", {
    owner: "resource",
    builtIn: () => import("./sections/BotControlsSection"),
  }),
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
