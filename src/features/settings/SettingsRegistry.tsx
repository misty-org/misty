import {
  Bell,
  Keyboard,
  Palette,
  SlidersHorizontal,
  UserCircle,
  type LucideIcon,
} from "lucide-react";
import { lazy, type ComponentType } from "react";
import { spaceIcons } from "@misty/ui";
import type { SettingOwnership } from "./device-preferences/registry";
import type { SettingsContentProps, SettingsSection } from "./settings_types";

type SettingsArea =
  "profile" | "general" | "notifications" | "appearance" | "shortcuts" | "apps" | "agents";

interface SettingsAreaInfo {
  label: string;
  icon: LucideIcon;
}

export const settingsAreas: Record<SettingsArea, SettingsAreaInfo> = {
  profile: { label: "Profile", icon: UserCircle },
  general: { label: "General", icon: SlidersHorizontal },
  notifications: { label: "Notifications", icon: Bell },
  appearance: { label: "Appearance", icon: Palette },
  shortcuts: { label: "Shortcuts", icon: Keyboard },
  apps: { label: "Apps", icon: spaceIcons.apps },
  agents: { label: "Agents", icon: spaceIcons.agents },
};

export const settingsAreaOrder: readonly SettingsArea[] = [
  "profile",
  "general",
  "notifications",
  "appearance",
  "shortcuts",
  "apps",
  "agents",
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
  section("profile", "computers", "Computers", resource),
  section("profile", "two-factor", "Security", resource),
  section("profile", "blocked", "Blocked", resource),
  section("profile", "account-removal", "Account removal", resource),
  section("general", "general", "Startup", { also: ["menu-bar"] }),
  section("general", "updates", "Updates"),
  section("general", "server", "Connection"),
  section("general", "network", "Network"),
  section("general", "diagnostics", "Diagnostics"),
  section("notifications", "notifications", undefined),
  section("appearance", "appearance", "Theme"),
  section("appearance", "display", "Display", { also: ["accessibility"] }),
  section("shortcuts", "shortcuts", undefined),
  section("apps", "apps-data", "Access"),
  section("agents", "models", "Engine"),
  section("agents", "engines-clis", "Installed", resource),
  section("agents", "engines-channels", "Channels", resource),
  section("agents", "agents-permissions", "Limits", resource),
  section("agents", "agents-approvals", "Approvals", resource),
  section("agents", "agents-folders", "Folders", resource),
  section("agents", "agents-lending", "Folders", resource),
  section("agents", "agents-versions", "Versions"),
  section("agents", "agents-sandbox", "Permissions", {
    also: ["agents-disk", "agents-computer-use"],
  }),
  section("agents", "agents-screens", "Power"),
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
