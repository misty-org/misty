import type { useAppStore } from "@/shell";
import type {
  LaunchOnLoginSnapshot,
  ReassignShortcutRequest,
  ResetShortcutRequest,
  ShortcutsSnapshot,
  UpdateShortcutRequest,
} from "@/native/ipc";

export const settingsSections = [
  "account",
  "status",
  "account-removal",
  "sessions",
  "two-factor",
  "password",
  "blocked",
  "website-data",
  "general",
  "menu-bar",
  "updates",
  "server",
  "network",
  "diagnostics",
  "notifications",
  "appearance",
  "display",
  "accessibility",
  "editor",
  "voice-audio",
  "voice-video",
  "shortcuts",
  "models",
  "engines-clis",
  "engines-channels",
  "agents-behavior",
  "agents-screens",
  "agents-permissions",
  "agents-approvals",
  "agents-folders",
  "agents-lending",
  "agents-versions",
  "agents-sandbox",
  "agents-disk",
  "agents-computer-use",
  "connected-apps",
  "mcp-servers",
] as const;

export type SettingsSection = (typeof settingsSections)[number];

export const isSettingsSection = (value: string): value is SettingsSection =>
  (settingsSections as readonly string[]).includes(value);

export type SettingValue =
  string | number | boolean | Record<string, unknown> | Array<Record<string, unknown>>;

export interface SettingsContentProps {
  document: Record<string, unknown>;
  launchOnLogin: LaunchOnLoginSnapshot | null;
  working: boolean;
  onSettingChange: (section: string, key: string, value: SettingValue) => void;
  onLoad: () => Promise<void>;
  onOpenResource?: (path: string) => void;
  onShortcutChange: (request: UpdateShortcutRequest) => Promise<void>;
  onShortcutReassign: (request: ReassignShortcutRequest) => Promise<void>;
  onResetShortcuts: (request?: ResetShortcutRequest) => Promise<void>;
  shortcuts: ShortcutsSnapshot | null;
  app: ReturnType<typeof useAppStore.getState>["app"];
}
