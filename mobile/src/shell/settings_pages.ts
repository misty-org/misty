import { Bell, Blocks, Brain, ChartNoAxesCombined, CircleUser, Info, Monitor, ShieldCheck, SunMoon, UserX, type LucideIcon } from "lucide-react-native";
import type { Pages } from "./pages";

type SettingsPage = { label: string; icon: LucideIcon; /** Other words someone may look for it with. */ keywords: string };

/** The pages Settings lists. The search finds them too. */
export const settingsPages = {
  Status: { label: "Status", icon: CircleUser, keywords: "online away busy" },
  Security: { label: "Security", icon: ShieldCheck, keywords: "password two factor sessions sign in" },
  Computers: { label: "Computers", icon: Monitor, keywords: "devices mac online" },
  Notifications: { label: "Notifications", icon: Bell, keywords: "lock screen alerts mute" },
  Appearance: { label: "Appearance", icon: SunMoon, keywords: "theme dark light" },
  Blocked: { label: "Blocked people", icon: UserX, keywords: "unblock" },
  Memory: { label: "Memory", icon: Brain, keywords: "remember agents" },
  Extensions: { label: "Skills and MCP servers", icon: Blocks, keywords: "extensions tools" },
  Usage: { label: "Usage", icon: ChartNoAxesCombined, keywords: "limits tokens cost plan" },
  About: { label: "About Misty", icon: Info, keywords: "version" },
} satisfies Partial<Record<keyof Pages, SettingsPage>>;

export type SettingsPageName = keyof typeof settingsPages;
