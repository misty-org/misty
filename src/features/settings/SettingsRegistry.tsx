import {
  Bell,
  Cpu,
  Keyboard,
  Mic,
  Palette,
  Plug,
  Shield,
  SlidersHorizontal,
  UserCircle,
  type LucideIcon,
} from "lucide-react";
import { lazy, type ComponentType } from "react";
import { spaceIcons } from "@misty/ui";
import type { SettingOwnership } from "./device-preferences/registry";
import type { SettingsContentProps, SettingsSection } from "./settings_types";

type SettingsArea =
  | "profile"
  | "security"
  | "general"
  | "notifications"
  | "appearance"
  | "voice"
  | "shortcuts"
  | "engines"
  | "agents"
  | "integrations";

interface SettingsAreaInfo {
  label: string;
  icon: LucideIcon;
}

export const settingsAreas: Record<SettingsArea, SettingsAreaInfo> = {
  profile: { label: "Profile", icon: UserCircle },
  security: { label: "Security", icon: Shield },
  general: { label: "General", icon: SlidersHorizontal },
  notifications: { label: "Notifications", icon: Bell },
  appearance: { label: "Appearance", icon: Palette },
  voice: { label: "Voice", icon: Mic },
  shortcuts: { label: "Shortcuts", icon: Keyboard },
  engines: { label: "Engines", icon: Cpu },
  agents: { label: "Agents", icon: spaceIcons.agents },
  integrations: { label: "Apps", icon: Plug },
};

export const settingsAreaOrder: readonly SettingsArea[] = [
  "profile",
  "security",
  "general",
  "notifications",
  "appearance",
  "voice",
  "shortcuts",
  "engines",
  "agents",
  "integrations",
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
  section("general", "general", "Startup", { also: ["menu-bar"] }),
  section("general", "updates", "Updates"),
  section("general", "server", "Connection"),
  section("general", "network", "Network"),
  section("general", "diagnostics", "Diagnostics"),
  section("notifications", "notifications", undefined),
  section("appearance", "appearance", "Theme"),
  section("appearance", "display", "Display", { also: ["accessibility"] }),
  section("appearance", "editor", "Editor & composer"),
  section("voice", "voice-audio", "Audio"),
  section("voice", "voice-video", "Video"),
  section("shortcuts", "shortcuts", undefined),
  section("engines", "models", "Default engine"),
  section("engines", "engines-clis", "Installed", resource),
  section("engines", "engines-channels", "Channels", resource),
  section("agents", "agents-behavior", "Behavior", { also: ["agents-screens"] }),
  section("agents", "agents-permissions", "Limits", resource),
  section("agents", "agents-approvals", "Approvals", resource),
  section("agents", "agents-folders", "Shared folders", resource),
  section("agents", "agents-lending", "Folder grants", resource),
  section("agents", "agents-versions", "Versions"),
  section("agents", "agents-sandbox", "Permissions", {
    also: ["agents-disk", "agents-computer-use"],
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
