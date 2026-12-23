import { devicesRoute } from "@/mobile/screens/computers/ComputersScreen";
import type { ReactNode } from "react";
import {
  Ban,
  Bell,
  MonitorSmartphone,
  Palette,
  Server,
  ShieldCheck,
  UserRound,
} from "lucide-react";
import { RowGroupStack, StackPage, appIcons, type IconSource, type StackApi } from "@misty/ui";
import {
  AccountSection,
  PasswordSection,
  ServerSection,
  SessionsSection,
  TwoFactorSection,
} from "@/features/account";
import { BlockedSection } from "@/features/presence";
import { NotificationsSection } from "@/features/settings";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";
import { useMobileNavigation } from "@/mobile/shell/mobile_navigation";

export type SettingTarget =
  | { kind: "section"; key: string; title: string; content: () => ReactNode }
  | { kind: "tab"; tab: "you" }
  | { kind: "computers" };

export type SettingEntry = {
  id: string;
  label: string;
  keywords: string[];
  leading: IconSource;
  target: SettingTarget;
};

export const mobileSettingEntries: SettingEntry[] = [
  {
    id: "profile",
    label: "Profile",
    keywords: ["account", "username", "email", "avatar"],
    leading: UserRound,
    target: {
      kind: "section",
      key: "profile",
      title: "Profile",
      content: () => <AccountSection />,
    },
  },
  {
    id: "security",
    label: "Security",
    keywords: ["two-factor", "2fa", "password", "totp", "backup codes"],
    leading: ShieldCheck,
    target: {
      kind: "section",
      key: "security",
      title: "Security",
      content: () => (
        <>
          <TwoFactorSection />
          <PasswordSection />
        </>
      ),
    },
  },
  {
    id: "sessions",
    label: "Devices & sessions",
    keywords: ["sessions", "devices", "sign out"],
    leading: MonitorSmartphone,
    target: {
      kind: "section",
      key: "sessions",
      title: "Devices & sessions",
      content: () => <SessionsSection />,
    },
  },
  {
    id: "notifications",
    label: "Notifications",
    keywords: ["push", "alerts", "mute", "notices"],
    leading: Bell,
    target: {
      kind: "section",
      key: "notifications",
      title: "Notifications",
      content: () => <NotificationsSection />,
    },
  },
  {
    id: "blocked",
    label: "Blocked people",
    keywords: ["block", "blocked", "people"],
    leading: Ban,
    target: {
      kind: "section",
      key: "blocked",
      title: "Blocked people",
      content: () => <BlockedSection />,
    },
  },
  {
    id: "server",
    label: "Server",
    keywords: ["deployment", "url", "host"],
    leading: Server,
    target: {
      kind: "section",
      key: "server",
      title: "Server",
      content: () => <ServerSection />,
    },
  },
  {
    id: "theme",
    label: "Theme",
    keywords: ["dark", "light", "system", "appearance"],
    leading: Palette,
    target: { kind: "tab", tab: "you" },
  },
  {
    id: "computers",
    label: "Devices",
    keywords: ["remote", "host", "desktop", "computers"],
    leading: appIcons.computers,
    target: { kind: "computers" },
  },
];

export function openMobileSettingTarget(target: SettingTarget, stack: StackApi | null) {
  if (target.kind === "tab") {
    useMobileNavigation.getState().setTab(target.tab);
    return;
  }
  if (!stack) {
    useMobileNavigation.getState().setTab("you");
    return;
  }
  if (target.kind === "computers") return stack.push(devicesRoute);
  stack.push({
    key: `search-setting:${target.key}`,
    title: target.title,
    render: () => (
      <StackPage>
        <MobilePageWrapper title={target.title}>
          <div className="px-3 pt-2 pb-8">
            <RowGroupStack>{target.content()}</RowGroupStack>
          </div>
        </MobilePageWrapper>
      </StackPage>
    ),
  });
}
