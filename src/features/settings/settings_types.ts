import type { useAppStore } from "@/app/shell";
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
  "computers",
  "two-factor",
  "blocked",
  "account-removal",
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
  "shortcuts",
  "apps-data",
  "models",
  "engines-clis",
  "engines-channels",
  "agents-permissions",
  "agents-approvals",
  "agents-folders",
  "agents-lending",
  "agents-versions",
  "agents-sandbox",
  "agents-disk",
  "agents-computer-use",
  "agents-screens",
] as const;

export type SettingsSection = (typeof settingsSections)[number];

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
