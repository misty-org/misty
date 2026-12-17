// T3 ConnectionsSettings (3230a8a3, MIT © 2026 T3 Tools Inc.) separates
// computers we reach from the controls for who can reach this computer.
import { useEffect, useState, type ReactNode } from "react";
import { RefreshCw } from "lucide-react";
import { Button, Text } from "@misty/ui";
import {
  ComputersSection,
  ServerSection,
  SessionsSection,
  RemoteAccessRows,
  openDeviceApproval,
  useHostsStore,
  useUserStore,
} from "@/features/account";
import { TerminalConnectionCheck, thisComputerDeviceId } from "@/features/agents";
import { useSpaceWindowStore } from "@/features/app-windows";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection as Section,
  openSettings,
  type SettingsContentProps,
} from "@/features/settings";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { readAPISessionGeneration } from "@/api/client/session";
import { localPagePath, navigationKey, useNavigationOwner } from "./shell_modes";
import { OAuthBrokerConnect } from "@/features/plugins/OAuthBrokerConnect";
import { OAUTH_BROKER_PROVIDERS } from "@/features/plugins/oauth_broker_client";
import { HostPickerDialog } from "./workbench/HostPicker";

function ComputerList({
  scope,
  open,
}: {
  scope?: string;
  open: SettingsContentProps["onOpenResource"];
}) {
  const [local, setLocal] = useState<string | null>();
  const [attempt, again] = useState(0);
  const load = useHostsStore((state) => state.load);
  useEffect(() => {
    let current = true;
    if (scope)
      void thisComputerDeviceId().then(
        (id) => {
          if (current) setLocal(id?.toLowerCase() || null);
        },
        () => {
          if (current) setLocal(null);
        },
      );
    return () => {
      current = false;
    };
  }, [scope, attempt]);
  return (
    <Section
      title="Connected computers"
      description={
        scope
          ? "Check an online computer’s terminal support over the Misty relay. This reads its Personal inventory without opening a session."
          : "Open Connections in Personal to check paired terminal support."
      }
      action={{
        icon: RefreshCw,
        label: "Refresh computers",
        onSelect: () => {
          setLocal(undefined);
          again((i) => i + 1);
          void load();
        },
      }}
    >
      {scope && local === null && (
        <Row
          label="Couldn’t identify this computer"
          description="Refresh computers to check again."
        >
          {null}
        </Row>
      )}
      <ComputersSection
        listOnly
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
              openTerminal={open ? () => open(localPagePath(null, "terminal")) : undefined}
            />
          );
        }}
      />
    </Section>
  );
}

export function ConnectionsSection({ onOpenResource }: SettingsContentProps) {
  const { account, profile, windowId } = useNavigationOwner();
  const signedIn = useUserStore((state) => state.me?.id);
  const space = useSpaceWindowStore((state) => state.identity.spaceId);
  const scope = navigationKey(account, profile, windowId, space);
  const [hostsOpen, setHostsOpen] = useState(false);
  return (
    <>
      <Section title="Connected server">
        <ServerSection />
        {account && account === signedIn && (
          <Row label="Pair a device" description="Review the one-time code from misty login.">
            <Button variant="secondary" onClick={() => openDeviceApproval()}>
              Enter code
            </Button>
          </Row>
        )}
        <Row
          label="Manage access"
          description="Review incoming control, device sessions and agent connections."
        >
          <Button variant="secondary" onClick={() => openSettings("access")}>
            View access
          </Button>
        </Row>
      </Section>
      {account && account === signedIn ? (
        <ComputerList
          key={JSON.stringify([scope, readAPISessionGeneration()])}
          scope={profile && windowId && space === null && hasTauriInternals() ? scope : undefined}
          open={onOpenResource}
        />
      ) : (
        <Row label="Sign in to see your computers">{null}</Row>
      )}
      <Section
        title="SSH remote hosts"
        description="Connect repos and worktrees to remote machines running misty-agents host bridge."
      >
        <Row
          label="Saved SSH hosts"
          description="Add or remove SSH targets and inspect remote host status."
        >
          <Button variant="secondary" onClick={() => setHostsOpen(true)}>
            Manage SSH hosts
          </Button>
        </Row>
      </Section>
      <Section
        title="Forges and issue trackers"
        description="Sign in through the stateless OAuth broker. Tokens are stored only in your OS keyring."
      >
        <div className="flex flex-col gap-2">
          {OAUTH_BROKER_PROVIDERS.map((provider) => (
            <OAuthBrokerConnect key={provider} provider={provider} />
          ))}
        </div>
      </Section>
      <HostPickerDialog
        open={hostsOpen}
        title="SSH remote hosts"
        manageOnly
        onClose={() => setHostsOpen(false)}
      />
    </>
  );
}

export function AccessSection({ children }: { children: ReactNode }) {
  const account = useUserStore((state) => state.me?.id);
  if (!account) return <Row label="Sign in to manage access">{null}</Row>;
  return (
    <>
      <Section title="Remote access" description="These permissions apply to this computer.">
        <RemoteAccessRows />
        <Row
          label="Connected computers"
          description="Check the connection to your other computers."
        >
          <Button variant="secondary" onClick={() => openSettings("connections")}>
            View connections
          </Button>
        </Row>
      </Section>
      <Section
        title="Device sessions"
        description="Review access to this account on the current Misty server."
      >
        <SessionsSection filterByDevice />
      </Section>
      <Section title="Agent access">{children}</Section>
    </>
  );
}
