import { useCallback, useEffect, useState, type ComponentType, type ReactNode } from "react";
import {
  Ban,
  Bell,
  ChevronRight,
  CreditCard,
  ExternalLink,
  KeyRound,
  Mic,
  MonitorSmartphone,
  Server,
  ShieldCheck,
  UserRound,
} from "lucide-react";
import {
  appIcons,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  LargeTitleHeader,
  ListRow,
  OptionSelect,
  PaneLoading,
  PresenceFace,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  StackPage,
  Text,
  notify,
  useStack,
} from "@misty/ui";
import { devicesRoute } from "@/mobile/screens/computers/ComputersScreen";
import { isMistyCloud, useServerChoice } from "@/api/deployment/server_choice";
import {
  AccountAvatar,
  AccountRemovalSection,
  AccountSection,
  PasswordSection,
  ServerSection,
  SessionsSection,
  TwoFactorSection,
  accountFetchMe,
  openOnWebsite,
  useAuth,
  useUserStore,
} from "@/features/account";
import {
  BlockedSection,
  CustomStatusDialog,
  saveStatus,
  statusChoices,
  useMyCustomStatus,
  useMyPresence,
  useMyShownPresence,
  useStatusStore,
} from "@/features/presence";
import {
  NotificationsSection,
  applyAppTheme,
  cachedAppThemeMode,
  type AppThemeMode,
} from "@/features/settings";
import { VoiceAudioSection, VoiceVideoSection } from "@/features/voice";

const themes: { value: AppThemeMode; label: string }[] = [
  { value: "system", label: "System" },
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
];

function LoadedAccountGate({ label, children }: { label: string; children: ReactNode }) {
  const { user } = useAuth();
  const me = useUserStore((state) => state.me);
  const ready = Boolean(user && me?.id === user.id);
  const [error, setError] = useState("");
  const userId = user?.id ?? "";

  const load = useCallback(() => {
    if (!userId) return;
    setError("");
    void accountFetchMe()
      .then((loaded) => {
        if (loaded.id === userId) useUserStore.getState().setMe(loaded);
      })
      .catch(() => setError("Your account couldn't be loaded."));
  }, [userId]);

  useEffect(() => {
    if (!ready && userId) load();
  }, [load, ready, userId]);

  if (!user) return null;
  if (!ready) {
    return <PaneLoading label={label} inline error={error || null} onRetry={load} />;
  }
  return <>{children}</>;
}

function MobileSignOutDialog({
  open,
  busy,
  onOpenChange,
  onConfirm,
}: {
  open: boolean;
  busy: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void;
}) {
  return (
    <Dialog open={open} onOpenChange={(next) => (busy ? undefined : onOpenChange(next))}>
      <DialogContent aria-describedby="mobile-sign-out-description" size="sm">
        <DialogHeader>
          <DialogTitle>Sign out of Misty?</DialogTitle>
          <DialogDescription id="mobile-sign-out-description">
            You can sign back in on this device anytime.
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={busy} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" size="lg" disabled={busy} onClick={onConfirm}>
            Sign out
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function NavigationRow({
  label,
  leading,
  trailing,
  external = false,
  disabled,
  onSelect,
}: {
  label: string;
  leading: ComponentType<{ className?: string }>;
  trailing?: string;
  external?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}) {
  const EndIcon = external ? ExternalLink : ChevronRight;
  return (
    <ListRow
      label={label}
      leading={leading}
      disabled={disabled}
      onOpen={onSelect}
      className="[&_[data-slot=list-row-trailing]]:pointer-events-none"
      trailing={
        <Text bare size="meta" tone="muted" className="inline-flex items-center gap-1">
          {trailing}
          <EndIcon className="size-4" aria-hidden />
        </Text>
      }
    />
  );
}

export function YouScreen() {
  const stack = useStack();
  const { user, transitioning, logout } = useAuth();
  const email = useUserStore((state) => state.me?.email) ?? user?.email ?? "";
  const cloud = useServerChoice((state) => isMistyCloud(state.choice));
  const presence = useMyPresence();
  const shown = useMyShownPresence();
  const mine = useStatusStore((state) => state.mine);
  const custom = useMyCustomStatus();
  const [customOpen, setCustomOpen] = useState(false);
  const [signOutOpen, setSignOutOpen] = useState(false);
  const [signingOut, setSigningOut] = useState(false);
  const [openingBilling, setOpeningBilling] = useState(false);
  const [theme, setTheme] = useState<AppThemeMode>(() => cachedAppThemeMode() ?? "dark");

  const openSection = (key: string, title: string, content: ReactNode) => {
    stack?.push({
      key: `you:${key}`,
      title,
      render: () => (
        <StackPage>
          <LargeTitleHeader title={title} />
          <RowGroupStack className="px-2 pb-8">{content}</RowGroupStack>
        </StackPage>
      ),
    });
  };

  const openBilling = async () => {
    if (openingBilling) return;
    setOpeningBilling(true);
    try {
      await openOnWebsite("/settings/subscription");
    } catch {
      notify({ message: "Plan and billing could not be opened.", tone: "error" });
    } finally {
      setOpeningBilling(false);
    }
  };

  const confirmSignOut = async () => {
    if (signingOut) return;
    setSigningOut(true);
    setSignOutOpen(false);
    try {
      await logout();
    } catch {
      notify({ message: "Could not sign out. Try again.", tone: "error" });
    } finally {
      setSigningOut(false);
    }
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
          <NavigationRow
            label="Notifications & push"
            leading={Bell}
            trailing="Manage"
            onSelect={() => openSection("notifications", "Notifications", <NotificationsSection />)}
          />
          <NavigationRow
            label="Audio & video"
            leading={Mic}
            trailing="Manage"
            onSelect={() =>
              openSection(
                "audio",
                "Audio & video",
                <>
                  <SettingsSection title="Audio">
                    <VoiceAudioSection />
                  </SettingsSection>
                  <SettingsSection title="Video">
                    <VoiceVideoSection />
                  </SettingsSection>
                </>,
              )
            }
          />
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
          <NavigationRow
            label="Profile"
            leading={UserRound}
            trailing="Edit"
            onSelect={() =>
              openSection(
                "account",
                "Profile",
                <SettingsSection>
                  <AccountSection />
                </SettingsSection>,
              )
            }
          />
          <NavigationRow
            label="Two-factor & password"
            leading={ShieldCheck}
            trailing="Manage"
            onSelect={() =>
              openSection(
                "security",
                "Security",
                <LoadedAccountGate label="Security">
                  <SettingsSection title="Two-factor">
                    <TwoFactorSection />
                  </SettingsSection>
                  <SettingsSection title="Password">
                    <PasswordSection />
                  </SettingsSection>
                </LoadedAccountGate>,
              )
            }
          />
          <NavigationRow
            label="Devices"
            leading={appIcons.computers}
            trailing="View"
            onSelect={() => stack?.push(devicesRoute)}
          />
          <NavigationRow
            label="Devices & sessions"
            leading={MonitorSmartphone}
            trailing="Manage"
            onSelect={() =>
              openSection(
                "sessions",
                "Devices & sessions",
                <SettingsSection>
                  <SessionsSection />
                </SettingsSection>,
              )
            }
          />
          <NavigationRow
            label="Blocked people"
            leading={Ban}
            trailing="View"
            onSelect={() =>
              openSection(
                "blocked",
                "Blocked people",
                <SettingsSection>
                  <BlockedSection />
                </SettingsSection>,
              )
            }
          />
          {cloud ? (
            <NavigationRow
              label="Plan & billing"
              leading={CreditCard}
              trailing="Manage"
              external
              disabled={openingBilling}
              onSelect={() => void openBilling()}
            />
          ) : null}
          <NavigationRow
            label="Server"
            leading={Server}
            trailing="Configure"
            onSelect={() =>
              openSection(
                "server",
                "Server",
                <SettingsSection>
                  <ServerSection />
                </SettingsSection>,
              )
            }
          />
          <NavigationRow
            label="Account removal"
            leading={KeyRound}
            trailing="Open"
            onSelect={() =>
              openSection(
                "removal",
                "Account removal",
                <LoadedAccountGate label="Account removal">
                  <SettingsSection>
                    <AccountRemovalSection />
                  </SettingsSection>
                </LoadedAccountGate>,
              )
            }
          />
        </SettingsSection>

        <SettingsSection title="Session">
          <SettingsRow label="Sign out">
            <Button
              variant="secondary"
              disabled={transitioning || signingOut}
              onClick={() => setSignOutOpen(true)}
            >
              Sign out
            </Button>
          </SettingsRow>
        </SettingsSection>
      </RowGroupStack>
      <CustomStatusDialog open={customOpen} onOpenChange={setCustomOpen} />
      <MobileSignOutDialog
        open={signOutOpen}
        busy={signingOut}
        onOpenChange={setSignOutOpen}
        onConfirm={() => void confirmSignOut()}
      />
    </StackPage>
  );
}
