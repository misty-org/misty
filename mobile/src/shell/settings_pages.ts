import {
  Bell,
  Blocks,
  Brain,
  Calendar,
  ChartNoAxesCombined,
  CircleUser,
  Clock,
  Cloud,
  FileDiff,
  HardDrive,
  Info,
  Monitor,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  SunMoon,
  UserX,
  Users,
  type LucideIcon,
} from "lucide-react-native";
import { phoneWord } from "./this_phone";
import type { Pages } from "./pages";

type SettingsPage = { label: string; icon: LucideIcon; /** Other words someone may look for it with. */ keywords: string };

/** The pages Settings lists. The search finds them too. */
export const settingsPages = {
  Status: { label: "Status", icon: CircleUser, keywords: "online away busy" },
  Accounts: { label: "Accounts", icon: Users, keywords: "switch add another account sign in" },
  Security: { label: "Security", icon: ShieldCheck, keywords: "password two factor sessions sign in" },
  DeviceTrust: { label: "Device trust & Bot safety", icon: ShieldAlert, keywords: "confirm device stop all bots revoke" },
  Recovery: { label: "24-hour device recovery", icon: Clock, keywords: "lost device backup code recovery" },
  Computers: { label: "Computers", icon: Monitor, keywords: "devices mac online default agent engine worktree branch prefix caps control log approvals folders" },
  Notifications: { label: "Notifications", icon: Bell, keywords: "lock screen alerts mute do not disturb quiet badge count sounds" },
  Appearance: { label: "Appearance", icon: SunMoon, keywords: "theme dark light link previews cards" },
  Diffs: { label: "Diffs", icon: FileDiff, keywords: "changes review wrap lines whitespace colors blue orange" },
  Storage: { label: `Storage on this ${phoneWord}`, icon: HardDrive, keywords: "clear cache space local" },
  Blocked: { label: "Blocked people", icon: UserX, keywords: "unblock" },
  Calendar: { label: "Calendar", icon: Calendar, keywords: "week day plan schedule due" },
  Memory: { label: "Memory", icon: Brain, keywords: "remember agents files tree" },
  Extensions: { label: "Skills and MCP servers", icon: Blocks, keywords: "extensions tools" },
  StorageAccounts: { label: "Storage accounts", icon: Cloud, keywords: "files google drive onedrive dropbox s3 webdav sftp nas cloud" },
  EditorAi: { label: "AI in code", icon: Sparkles, keywords: "openrouter key autocomplete inline edit model editor" },
  Usage: { label: "Usage", icon: ChartNoAxesCombined, keywords: "limits tokens cost plan" },
  About: { label: "About Misty", icon: Info, keywords: "version what's new licenses open source notices terms privacy support" },
} satisfies Partial<Record<keyof Pages, SettingsPage>>;

export type SettingsPageName = keyof typeof settingsPages;
