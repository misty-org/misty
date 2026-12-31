import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { Button, SettingsSection, Text } from "@misty-ui/desktop";
import { readAPISessionGeneration } from "@/api/client/session";
import {
  AccountRecoverySection,
  ComputersSection,
  DeviceTrustSection,
  ThisComputerSection,
  openDeviceApproval,
  useHostsStore,
  useUserStore,
} from "@/features/account";
import { TerminalConnectionCheck, thisComputerDeviceId } from "@/features/agents";
import { DeviceHubSection } from "@/features/devices/hub";
import { DesktopSettingsRow as Row, useSettingsSectionAction } from "@/features/settings";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { MobilePairingSection } from "@/desktop/shell/DesktopLayout/account/MobilePairingSection";
import { HostPickerDialog } from "@/desktop/shell/DesktopLayout/build-page/HostPicker";
import type { DeviceSection } from "@/shared/lib/devicesDialog";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { HubColumn, HubSection } from "./HubColumn";

/** The account's computers. With a scope, each one that answers can have its terminals checked. */
function ComputerRows({ scope }: { scope?: string }) {
  const [local, setLocal] = useState<string | null>();
  const [attempt, again] = useState(0);
  const load = useHostsStore((state) => state.load);
  useSettingsSectionAction({
    icon: RefreshCw,
    label: "Refresh computers",
    onSelect: () => {
      setLocal(undefined);
      again((times) => times + 1);
      void load();
    },
  });
  useEffect(() => {
    let current = true;
    const found = (id: string | null) => {
      if (current) setLocal(id?.toLowerCase() || null);
    };
    if (scope) void thisComputerDeviceId().then(found, () => found(null));
    return () => {
      current = false;
    };
  }, [scope, attempt]);
  return (
    <>
      {scope && local === null ? (
        <Row
          label="Couldn’t identify this computer"
          description="Refresh computers to check again."
        >
          {null}
        </Row>
      ) : null}
      <ComputersSection
        check={(device) => {
          if (!scope || !local) return null;
          if (device.id.toLowerCase() === local)
            return (
              <Text tone="muted" size="meta">
                This device
              </Text>
            );
          if (!device.online || !device.remote_control) return null;
          return (
            <TerminalConnectionCheck
              key={device.id}
              scope={scope}
              machine={{ id: device.id, name: device.name || "Computer" }}
            />
          );
        }}
      />
    </>
  );
}

function SshServers() {
  const [open, setOpen] = useState(false);
  return (
    <SettingsSection title="SSH servers">
      <Row
        label="Saved servers"
        description="Open projects on servers you reach with SSH. Misty uses your own SSH settings and keys."
      >
        <Button variant="secondary" onClick={() => setOpen(true)}>
          Manage servers
        </Button>
      </Row>
      <HostPickerDialog open={open} onClose={() => setOpen(false)} />
    </SettingsSection>
  );
}

/** Every computer and phone of the account, who may reach this one, and what is plugged in. */
export function HubDevices({ at, inDialog }: { at?: DeviceSection; inDialog?: boolean }) {
  const { account, profile, windowId } = useNavigationOwner();
  const signedIn = useUserStore((state) => state.me?.id);
  const scope = globalScopeKey(account, profile, windowId);
  const mine = Boolean(account) && account === signedIn;
  return (
    <HubColumn at={at} inDialog={inDialog}>
      <HubSection id="connections" title="Your devices">
        {mine ? (
          <>
            <ComputerRows
              key={JSON.stringify([scope, readAPISessionGeneration()])}
              scope={profile && windowId && hasTauriInternals() ? scope : undefined}
            />
            <DeviceTrustSection />
            <Row label="Pair a device" description="Review the one-time code from misty login.">
              <Button variant="secondary" onClick={() => openDeviceApproval()}>
                Enter code
              </Button>
            </Row>
            <AccountRecoverySection />
          </>
        ) : (
          <Row label="Sign in to see your computers">{null}</Row>
        )}
      </HubSection>
      {signedIn ? (
        <HubSection id="access" title="This computer">
          <ThisComputerSection />
        </HubSection>
      ) : null}
      <HubSection id="mobile-pairing" title="Pair phone">
        <MobilePairingSection />
      </HubSection>
      <SshServers />
      <HubSection id="device-hub" title="Simulators">
        <DeviceHubSection />
      </HubSection>
    </HubColumn>
  );
}
