import {
  Activity,
  Check,
  FileCode2,
  Plus,
  RefreshCw,
  SlidersHorizontal,
  Star,
  Trash2,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Button, MenuItem, PaneLoading, Text, notify } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { DeviceEnvironmentDialog } from "./DeviceEnvironmentDialog";
import { EnvironmentSyncDialog } from "./EnvironmentSyncPanel";
import { AddComputerDialog } from "./AddComputerDialog";
import { ManageHostDialog } from "./ManageHostDialog";
import { RemoveDeviceDialog, type RemovableDeviceTarget } from "./RemoveDeviceDialog";
import type { AccountDeviceRow } from "@/features/account/api/accountTypes";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useHostsStore,
} from "@/features/account/devices/remoteControl";
import { useUserStore } from "@/features/account/sessions/useUserStore";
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
}: {
  check?(row: AccountDeviceRow): ReactNode;
} = {}) {
  const loaded = useHostsStore((state) => state.loaded);
  const failed = useHostsStore((state) => !!state.error);
  const devices = useHostsStore((state) => state.devices);
  const load = useHostsStore((state) => state.load);
  const makeMain = useHostsStore((state) => state.makeMain);
  const accountId = useUserStore((state) => state.me?.id || state.accountId || "");
  const [inspecting, setInspecting] = useState<{ id: string; name: string } | null>(null);
  const [configuringEnv, setConfiguringEnv] = useState<{ id: string; name: string } | null>(null);
  const [syncSettingsOpen, setSyncSettingsOpen] = useState(false);
  const [addComputerOpen, setAddComputerOpen] = useState(false);
  const [managingDevice, setManagingDevice] = useState<AccountDeviceRow | null>(null);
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
      {failed ? (
        <Row label="Couldn’t refresh computers">
          <Button variant="secondary" onClick={() => void load()}>
            Retry
          </Button>
        </Row>
      ) : !loaded ? (
        <PaneLoading label="Reading computers" inline />
      ) : !computers.length ? (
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
              description={computer.main ? "Main device" : computer.platform}
              menu={
                <>
                  <MenuItem
                    icon={SlidersHorizontal}
                    label="Manage computer & updates"
                    onSelect={() => setManagingDevice(computer)}
                  />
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
      <Row
        label="Add a computer"
        description="Step-by-step commands for macOS, Windows, headless Linux, or WSL with live connection detection."
      >
        <Button size="sm" variant="primary" icon={Plus} onClick={() => setAddComputerOpen(true)}>
          Add a computer
        </Button>
      </Row>
      <Row
        label="Shared settings across computers"
        description="Sync enabled skills, MCP service names, and policies across your computers without copying keys or sign-ins."
      >
        <Button
          size="sm"
          variant="secondary"
          icon={RefreshCw}
          onClick={() => setSyncSettingsOpen(true)}
        >
          Sync settings
        </Button>
      </Row>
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
      <EnvironmentSyncDialog open={syncSettingsOpen} onClose={() => setSyncSettingsOpen(false)} />
      <AddComputerDialog open={addComputerOpen} onClose={() => setAddComputerOpen(false)} />
      <ManageHostDialog
        device={managingDevice}
        onClose={() => setManagingDevice(null)}
        onRemove={(target) =>
          setRemoving({
            id: target.id,
            name: target.name || "Device",
            platform: target.platform,
          })
        }
      />
    </>
  );
}
