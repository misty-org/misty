import { useState, type ReactNode } from "react";
import {
  Ban,
  Bell,
  ChevronRight,
  KeyRound,
  MonitorSmartphone,
  Server,
  ShieldCheck,
  UserRound,
} from "lucide-react";
import {
  Button,
  LargeTitleHeader,
  OptionSelect,
  PresenceFace,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  StackPage,
  useStack,
} from "@misty/ui";
import {
  AccountRemovalSection,
  AccountSection,
  PasswordSection,
  ServerSection,
  SessionsSection,
  TwoFactorSection,
  useAuth,
  useUserStore,
} from "@/features/account";
import { BlockedSection, useMyPresence, useStatusStore } from "@/features/presence";
import {
  NotificationsSection,
  applyAppTheme,
  cachedAppThemeMode,
  type AppThemeMode,
} from "@/features/settings";
import { AccountAvatar } from "@/layouts/DesktopLayout/NavRail";
import {
  CustomStatusDialog,
  saveStatus,
  statusChoices,
  useMyCustomStatus,
  useMyShownPresence,
} from "@/layouts/DesktopLayout/StatusMenu";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";

const themes: { value: AppThemeMode; label: string }[] = [
  { value: "system", label: "System" },
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
];

export function YouScreen() {
  const stack = useStack();
  const { user, transitioning, logout } = useAuth();
  const email = useUserStore((state) => state.me?.email) ?? user?.email ?? "";
  const presence = useMyPresence();
  const shown = useMyShownPresence();
  const mine = useStatusStore((state) => state.mine);
  const custom = useMyCustomStatus();
  const [customOpen, setCustomOpen] = useState(false);
  const [theme, setTheme] = useState<AppThemeMode>(() => cachedAppThemeMode() ?? "dark");

  const openSection = (key: string, title: string, content: ReactNode) => {
    stack?.push({
      key: `you:${key}`,
      title,
      render: () => (
        <StackPage>
          <MobilePageWrapper title={title}>
            <div className="px-3 pt-2 pb-8">
              <RowGroupStack>{content}</RowGroupStack>
            </div>
          </MobilePageWrapper>
        </StackPage>
      ),
    });
  };

  return (
    <StackPage>
      <LargeTitleHeader title="You" />
      <RowGroupStack className="px-2 pb-6">
        <SettingsSection>
          <SettingsRow
            label={user?.username || email}
            description={user?.username ? email : undefined}
            leading={
              <PresenceFace presence={shown} face="lg">
                <AccountAvatar size="lg" shape="circle" />
              </PresenceFace>
            }
          />
        </SettingsSection>

        <SettingsSection title="Status">
          <SettingsRow label="Status">
            <OptionSelect
              aria-label="Status"
              value={presence === "idle" ? "online" : mine.chosen}
              options={statusChoices}
              onValueChange={(value) => {
                const chosen = statusChoices.find((choice) => choice.value === value)?.value;
                if (chosen && chosen !== mine.chosen)
                  void saveStatus({ ...useStatusStore.getState().mine, chosen });
              }}
            />
          </SettingsRow>
          <SettingsRow label="Custom status" description={custom || undefined}>
            <Button variant="secondary" onClick={() => setCustomOpen(true)}>
              {custom ? "Edit" : "Set"}
            </Button>
          </SettingsRow>
        </SettingsSection>

        <SettingsSection title="Preferences">
          <SettingsRow label="Notifications & push" leading={<Bell />}>
            <Button
              variant="quiet"
              size="sm"
              iconEnd={ChevronRight}
              onClick={() =>
                openSection("notifications", "Notifications", <NotificationsSection />)
              }
            >
              Manage
            </Button>
          </SettingsRow>
          <SettingsRow label="Theme">
            <OptionSelect
              aria-label="Theme"
              value={theme}
              options={themes}
              onValueChange={(value) => {
                const mode = themes.find((item) => item.value === value)?.value;
                if (!mode) return;
                setTheme(mode);
                applyAppTheme(mode);
              }}
            />
          </SettingsRow>
        </SettingsSection>

        <SettingsSection title="Account & Security">
          <SettingsRow label="Profile" leading={<UserRound />}>
            <Button
              variant="quiet"
              size="sm"
              iconEnd={ChevronRight}
              onClick={() => openSection("account", "Profile", <AccountSection />)}
            >
              Edit
            </Button>
          </SettingsRow>
          <SettingsRow label="Two-factor & password" leading={<ShieldCheck />}>
            <Button
              variant="quiet"
              size="sm"
              iconEnd={ChevronRight}
              onClick={() =>
                openSection(
                  "security",
                  "Security",
                  <>
                    <TwoFactorSection />
                    <PasswordSection />
                  </>,
                )
              }
            >
              Manage
            </Button>
          </SettingsRow>
          <SettingsRow label="Devices & sessions" leading={<MonitorSmartphone />}>
            <Button
              variant="quiet"
              size="sm"
              iconEnd={ChevronRight}
              onClick={() => openSection("sessions", "Devices & sessions", <SessionsSection />)}
            >
              Manage
            </Button>
          </SettingsRow>
          <SettingsRow label="Blocked people" leading={<Ban />}>
            <Button
              variant="quiet"
              size="sm"
              iconEnd={ChevronRight}
              onClick={() => openSection("blocked", "Blocked people", <BlockedSection />)}
            >
              View
            </Button>
          </SettingsRow>
          <SettingsRow label="Server" leading={<Server />}>
            <Button
              variant="quiet"
              size="sm"
              iconEnd={ChevronRight}
              onClick={() => openSection("server", "Server", <ServerSection />)}
            >
              Configure
            </Button>
          </SettingsRow>
          <SettingsRow label="Account removal" leading={<KeyRound />}>
            <Button
              variant="quiet"
              size="sm"
              iconEnd={ChevronRight}
              onClick={() => openSection("removal", "Account removal", <AccountRemovalSection />)}
            >
              Open
            </Button>
          </SettingsRow>
        </SettingsSection>

        <SettingsSection title="Session">
          <SettingsRow label="Sign out">
            <Button variant="secondary" disabled={transitioning} onClick={() => void logout()}>
              Sign out
            </Button>
          </SettingsRow>
        </SettingsSection>
      </RowGroupStack>
      <CustomStatusDialog open={customOpen} onOpenChange={setCustomOpen} />
    </StackPage>
  );
}
