import type { useAppStore } from "@app/shell";
import type {
  LaunchOnLoginSnapshot,
  ReassignShortcutRequest,
  ResetShortcutRequest,
  ShortcutsSnapshot,
  UpdateShortcutRequest,
} from "@api/native/ipc";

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
  "migrations",
  "menu-bar",
  "updates",
  "about",
  "open-source-licenses",
  "network",
  "browser",
  "maintenance",
  "diagnostics",
  "notifications",
  "appearance",
  "display",
  "accessibility",
  "source-control",
  "diffs",
  "worktrees",
  "files-access",
  "files-google-drive",
  "files-onedrive",
  "files-dropbox",
  "files-s3",
  "files-webdav",
  "files-sftp",
  "files-versions",
  "files-backups",
  "chat",
  "snap-shot",
  "voice-audio",
  "voice-transcription",
  "voice-video",
  "shortcuts",
  "agents-behavior",
  "agents-permissions",
  "agents-approvals",
  "agents-folders",
  "agents-lending",
  "agents-sandbox",
  "agents-buddy",
  "bot-controls",
] as const;

export type SettingsSection = (typeof settingsSections)[number];

export const isSettingsSection = (value: string): value is SettingsSection =>
  (settingsSections as readonly string[]).includes(value);

export type SettingValue =
  | string
  | number
  | boolean
  | Record<string, unknown>
  | Array<Record<string, unknown>>;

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
