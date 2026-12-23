import { Bell, Blocks, Brain, ChartNoAxesCombined, MonitorSmartphone, type LucideIcon } from "lucide-react-native";
import type { Pages } from "./pages";

type SettingsPage = { label: string; icon: LucideIcon; /** Other words someone may look for it with. */ keywords: string };

/** The pages Settings lists. The search finds them too. */
export const settingsPages = {
  Devices: { label: "Devices", icon: MonitorSmartphone, keywords: "computers mac online" },
  Notifications: { label: "Notifications", icon: Bell, keywords: "lock screen alerts mute" },
  Memory: { label: "Memory", icon: Brain, keywords: "remember agents" },
  Extensions: { label: "Skills and MCP servers", icon: Blocks, keywords: "extensions tools" },
  Usage: { label: "Usage", icon: ChartNoAxesCombined, keywords: "limits tokens cost plan" },
} satisfies Partial<Record<keyof Pages, SettingsPage>>;

export type SettingsPageName = keyof typeof settingsPages;
