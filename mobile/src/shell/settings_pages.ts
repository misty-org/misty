import {
  Bell,
  Blocks,
  Cpu,
  ChartNoAxesCombined,
  CircleUser,
  Clock,
  FileDiff,
  HardDrive,
  Info,
  Monitor,
  Server,
  ShieldAlert,
  ShieldCheck,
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
  Notifications: { label: "Notifications", icon: Bell, keywords: "lock screen alerts mute do not disturb quiet badge count sounds" },
  Appearance: { label: "Appearance", icon: SunMoon, keywords: "theme dark light link previews cards start page open on first" },
  Diffs: { label: "Diffs", icon: FileDiff, keywords: "changes review wrap lines whitespace colors blue orange" },
  Storage: { label: `Storage on this ${phoneWord}`, icon: HardDrive, keywords: "clear cache space local" },
  Blocked: { label: "Blocked people", icon: UserX, keywords: "unblock" },
  Usage: { label: "Usage", icon: ChartNoAxesCombined, keywords: "limits tokens cost plan" },
  About: { label: "About Misty", icon: Info, keywords: "version what's new licenses open source notices terms privacy support" },
} satisfies Partial<Record<keyof Pages, SettingsPage>>;

export type SettingsPageName = keyof typeof settingsPages;

/** The pages Hub lists. The search finds them too. */
export const hubPages = {
  Extensions: { label: "Extensions", icon: Blocks, keywords: "skills mcp servers tools" },
  HubAgents: { label: "Agents", icon: Cpu, keywords: "claude code codex installed signed in version" },
  Computers: { label: "Devices", icon: Monitor, keywords: "computers mac online default agent engine worktree branch prefix caps control log approvals folders" },
  DeviceTrust: { label: "Device trust & Bot safety", icon: ShieldAlert, keywords: "confirm device stop all bots revoke" },
  Recovery: { label: "24-hour device recovery", icon: Clock, keywords: "lost device backup code recovery" },
  ServerStatus: { label: "Server", icon: Server, keywords: "health backup version update owner" },
} satisfies Partial<Record<keyof Pages, SettingsPage>>;
