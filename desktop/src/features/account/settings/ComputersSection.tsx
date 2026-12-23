import { Activity, Check, FileCode2, Laptop, Star } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Button, MenuItem, PaneLoading, Text, notify } from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { RemoteAccessRows } from "./RemoteAccessRows";
import { DeviceEnvironmentDialog } from "./DeviceEnvironmentDialog";
import type { AccountDeviceRow } from "@/features/account/api/account_types";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useHostsStore,
} from "@/features/account/devices/remote_control";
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
  const [inspecting, setInspecting] = useState<{ id: string; name: string } | null>(null);
  const [configuringEnv, setConfiguringEnv] = useState<{ id: string; name: string } | null>(null);

  useEffect(() => {
    installRemoteControlRealtime();
    void load();
  }, [load]);

  const computers = computerDevicesOf(devices);

  // Never retain the inspector for an offline, revoked or removed device.
  const live =
    inspecting && !failed
      ? computers.find((row) => row.id === inspecting.id && row.online && row.remote_control)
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
        computers.map((computer) => (
          <Row
            key={computer.id}
            label={computer.name || "Device"}
            description={[
              computer.is_main ? "Main device" : computer.platform,
              activeHostId === computer.id ? "Active remote host" : null,
            ]
              .filter(Boolean)
              .join(", ")}
            menu={
              <>
                {computer.online && computer.remote_control ? (
                  <MenuItem
                    icon={Activity}
                    label="Inspect live host"
                    onSelect={() =>
                      setInspecting({ id: computer.id, name: computer.name || "Device" })
                    }
                  />
                ) : null}
                {computer.online && computer.remote_control ? (
                  <MenuItem
                    icon={FileCode2}
                    label="Configure environment.toml"
                    onSelect={() =>
                      setConfiguringEnv({ id: computer.id, name: computer.name || "Device" })
                    }
                  />
                ) : null}
                {computer.online && computer.remote_control ? (
                  <MenuItem
                    icon={Laptop}
                    label="Use as active remote host"
                    disabled={activeHostId === computer.id}
                    onSelect={() => {
                      setActiveHost(computer.id);
                      notify({ message: `Using ${computer.name || "Device"} for remote actions` });
                    }}
                  />
                ) : null}
                <MenuItem
                  icon={computer.is_main ? Check : Star}
                  label="Make main"
                  disabled={computer.is_main}
                  onSelect={() => {
                    void makeMain(computer.id).catch((error: unknown) =>
                      notify({ message: errorText(error), tone: "error" }),
                    );
                  }}
                />
              </>
            }
          >
            <Text size="meta" tone="muted">
              {!computer.remote_control
                ? "Remote control off"
                : computer.online
                  ? "Online"
                  : "Asleep"}
            </Text>
            {check?.(computer)}
          </Row>
        ))}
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
    </>
  );
}
