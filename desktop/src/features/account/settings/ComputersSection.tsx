import { Activity, Check, FileCode2, Laptop, Star, Trash2 } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Button, MenuItem, PaneLoading, Text, notify } from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { RemoteAccessRows } from "./RemoteAccessRows";
import { DeviceEnvironmentDialog } from "./DeviceEnvironmentDialog";
import { DeviceTrustSection } from "./DeviceTrustSection";
import { AccountRecoverySection } from "./AccountRecoverySection";
import { RemoveDeviceDialog, type RemovableDeviceTarget } from "./RemoveDeviceDialog";
import type { AccountDeviceRow } from "@/features/account/api/account_types";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useHostsStore,
} from "@/features/account/devices/remote_control";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { LiveHostPanel, useLiveHost } from "@/features/account/devices/LiveHost";
import { errorText } from "@/shared/lib/format";

export function LiveHostDialog({
  hostId,
  name,
  onClose,
}: {
  hostId: string | null;
  name: string;
  onClose(): void;
}) {
  const live = useLiveHost(hostId);
  return <LiveHostPanel live={live} hostId={hostId} name={name} onClose={onClose} />;
}

export function ComputersSection({
  check,
  listOnly = false,
}: {
  check?(row: AccountDeviceRow): ReactNode;
  listOnly?: boolean;
} = {}) {
  const loaded = useHostsStore((state) => state.loaded);
  const failed = useHostsStore((state) => !!state.error);
  const devices = useHostsStore((state) => state.devices);
  const activeHostId = useHostsStore((state) => state.activeHostId);
  const setActiveHost = useHostsStore((state) => state.setActiveHost);
  const load = useHostsStore((state) => state.load);
  const makeMain = useHostsStore((state) => state.makeMain);
  const accountId = useUserStore((state) => state.me?.id || state.accountId || "");
  const [inspecting, setInspecting] = useState<{ id: string; name: string } | null>(null);
  const [configuringEnv, setConfiguringEnv] = useState<{ id: string; name: string } | null>(null);
  const [removing, setRemoving] = useState<RemovableDeviceTarget | null>(null);

  useEffect(() => {
    installRemoteControlRealtime();
    void load();
  }, [load]);

  const computers = computerDevicesOf(devices);

  // Never retain the inspector for an offline, revoked or removed device.
  const live =
    inspecting && !failed
      ? computers.find(
          (row) =>
            row.id === inspecting.id &&
            (row.host_online ?? row.online) &&
            row.remote_control &&
            !row.revoked_at,
        )
      : undefined;
  useEffect(() => {
    if (inspecting && !live) setInspecting(null);
  }, [inspecting, live]);
  return (
    <>
      {!listOnly && <RemoteAccessRows />}
      {!listOnly ? (
        <Row
          label="This computer’s environment"
          description="Edit ~/.misty/environment.toml and inspect installed agent CLIs."
        >
          <Button
            variant="secondary"
            icon={FileCode2}
            onClick={() => setConfiguringEnv({ id: "local", name: "This computer" })}
          >
            Configure
          </Button>
        </Row>
      ) : null}
      {failed ? (
        <Row label="Couldn’t refresh computers">
          <Button variant="secondary" onClick={() => void load()}>
            Retry
          </Button>
        </Row>
      ) : !loaded ? (
        <PaneLoading label="Reading computers" inline />
      ) : !computers.length && listOnly ? (
        <Row
          label="No connected computers"
          description="Sign in to Misty on another supported computer to see it here."
        >
          {null}
        </Row>
      ) : null}
      {!failed &&
        computers.map((computer) => {
          const hostOnline = computer.host_online ?? computer.online;
          const reachable = Boolean(hostOnline && computer.remote_control && !computer.revoked_at);
          return (
            <Row
              key={computer.id}
              label={computer.name || "Device"}
              description={[
                computer.main ? "Main device" : computer.platform,
                activeHostId === computer.id ? "Active remote host" : null,
              ]
                .filter(Boolean)
                .join(", ")}
              menu={
                <>
                  {reachable ? (
                    <MenuItem
                      icon={Activity}
                      label="Inspect live host"
                      onSelect={() =>
                        setInspecting({ id: computer.id, name: computer.name || "Device" })
                      }
                    />
                  ) : null}
                  {reachable ? (
                    <MenuItem
                      icon={FileCode2}
                      label="Configure environment.toml"
                      onSelect={() =>
                        setConfiguringEnv({ id: computer.id, name: computer.name || "Device" })
                      }
                    />
                  ) : null}
                  {reachable ? (
                    <MenuItem
                      icon={Laptop}
                      label="Use as active remote host"
                      disabled={activeHostId === computer.id}
                      onSelect={() => {
                        setActiveHost(computer.id);
                        notify({
                          message: `Using ${computer.name || "Device"} for remote actions`,
                        });
                      }}
                    />
                  ) : null}
                  <MenuItem
                    icon={computer.main ? Check : Star}
                    label="Make main"
                    disabled={computer.main}
                    onSelect={() => {
                      void makeMain(computer.id).catch((error: unknown) =>
                        notify({ message: errorText(error), tone: "error" }),
                      );
                    }}
                  />
                  <MenuItem
                    icon={Trash2}
                    label="Remove this device"
                    danger
                    onSelect={() =>
                      setRemoving({
                        id: computer.id,
                        name: computer.name || "Device",
                        platform: computer.platform,
                      })
                    }
                  />
                </>
              }
            >
              <Text size="meta" tone="muted">
                {!computer.remote_control ? "Remote control off" : hostOnline ? "Online" : "Asleep"}
              </Text>
              {check?.(computer)}
            </Row>
          );
        })}
      {!listOnly ? (
        <>
          <DeviceTrustSection />
          <AccountRecoverySection />
        </>
      ) : null}
      <LiveHostDialog
        key={live?.id ?? ""}
        hostId={live?.id ?? null}
        name={live?.name || "Device"}
        onClose={() => setInspecting(null)}
      />
      <DeviceEnvironmentDialog
        key={configuringEnv?.id ?? ""}
        hostId={configuringEnv?.id ?? null}
        name={configuringEnv?.name || "Device"}
        onClose={() => setConfiguringEnv(null)}
      />
      <RemoveDeviceDialog
        device={removing}
        accountId={accountId}
        onClose={() => setRemoving(null)}
        onRemoved={() => void load()}
      />
    </>
  );
}
