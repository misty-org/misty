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
  "connections",
  "access",
  "two-factor",
  "password",
  "blocked",
  "website-data",
  "general",
  "menu-bar",
  "updates",
  "about",
  "open-source-licenses",
  "server",
  "network",
  "browser",
  "maintenance",
  "diagnostics",
  "notifications",
  "appearance",
  "display",
  "accessibility",
  "editor",
  "source-control",
  "projects",
  "diffs",
  "worktrees",
  "files-access",
  "files-agents",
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
  "models",
  "engines-clis",
  "engines-channels",
  "device-hub",
  "mobile-pairing",
  "agents-behavior",
  "agents-permissions",
  "agents-approvals",
  "agents-folders",
  "agents-lending",
  "agents-sandbox",
  "agents-buddy",
  "bot-controls",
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
