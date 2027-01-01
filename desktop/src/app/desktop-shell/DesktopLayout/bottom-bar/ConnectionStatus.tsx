import { lazyPart } from "@shared/lib/LazyPart";
import { Coffee, Laptop, RefreshCw, Server, Settings } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  ListRow,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  PaneLoading,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverText,
  StateMark,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useHostsStore,
  useUserStore,
} from "@features/account";
import {
  changeAwakeMode,
  refreshAwakeStatus,
  thisComputerDeviceId,
  useAwakeStatus,
} from "@features/agents";
import { openDevicesDialog } from "@shared/lib/devicesDialog";
import { useSpacesConnection } from "@features/spaces";
import { SyncStatusPanelContent, SyncStatusPopover, useSyncSummary } from "@features/account/sync";
import { hasTauriInternals } from "@shared/platform/tauri";

const LiveHostDialog = lazyPart(() =>
  import("@features/account/settings/ComputersSection").then((module) => module.LiveHostDialog),
);

const awakeModes = [
  ["untilQuit", "On until Misty quits"],
  ["auto", "While agents work"],
  ["off", "Allow normal sleep"],
  ["minutes15", "For 15 minutes"],
  ["hour", "For 1 hour"],
  ["hours2", "For 2 hours"],
] as const;

export function KeepAwakeStatus() {
  return hasTauriInternals() ? <AwakeMenu /> : null;
}

function AwakeMenu() {
  const { enabled, status, failed } = useAwakeStatus();
  const [busy, setBusy] = useState(false);
  const mode = status?.manual
    ? status.until
      ? "timed"
      : "untilQuit"
    : enabled === undefined
      ? ""
      : enabled
        ? "auto"
        : "off";
  const detail = failed
    ? "Unavailable"
    : !status
      ? "Checking"
      : status.until
        ? `Until ${new Date(status.until).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}`
        : status.manual
          ? "On until quit"
          : status.active
            ? "Active"
            : enabled
              ? "Idle"
              : "Off";
  const choose = async (value: string) => {
    const option = awakeModes.find(([id]) => id === value);
    if (busy || !option) return;
    setBusy(true);
    try {
      await changeAwakeMode(option[0]);
    } catch {
      notify({ message: "Couldn’t change the sleep setting. Try again.", tone: "error" });
    } finally {
      setBusy(false);
    }
  };
  return (
    <DropdownMenu
      modal={false}
      onOpenChange={(open) => {
        if (open) void refreshAwakeStatus();
      }}
    >
      <MenuTrigger
        iconOnly
        icon={Coffee}
        label={`Keep computer awake, ${detail}`}
        aria-pressed={Boolean(status?.active)}
      />
      <DropdownMenuContent align="end" side="top" width="lg" aria-label="Keep computer awake">
        <div className="flex items-center justify-between gap-2 p-2">
          <Text size="control" weight="medium">
            Keep awake
          </Text>
          {busy || (!status && !failed) ? (
            <PaneLoading row label="Checking sleep setting" />
          ) : (
            <Text size="meta" tone="muted">
              {detail}
            </Text>
          )}
        </div>
        <MenuRadioGroup value={mode} onValueChange={(value) => void choose(value)}>
          {awakeModes.slice(0, 3).map(([id, label]) => (
            <MenuRadioItem key={id} value={id} label={label} disabled={busy} />
          ))}
        </MenuRadioGroup>
        <MenuSeparator />
        {awakeModes.slice(3).map(([id, label]) => (
          <MenuItem key={id} label={label} disabled={busy} onSelect={() => void choose(id)} />
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

export function MachinesStatus() {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  return account ? <ComputerMenu key={account} /> : null;
}

export function SyncStatus() {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  return account ? <SyncStatusPopover /> : null;
}

function ComputerMenu({ onCloseInspector }: { onCloseInspector?: () => void }) {
  const connected = useSpacesConnection((state) => state.state === "connected");
  const syncSummary = useSyncSummary();
  const devices = useHostsStore((state) => state.devices);
  const error = useHostsStore((state) => state.error);
  const loaded = useHostsStore((state) => state.loaded);
  const load = useHostsStore((state) => state.load);
  const [open, setOpen] = useState(false);
  const [inspect, setInspect] = useState<string>();
  const [local, setLocal] = useState<string | null>();
  const [revision, setRevision] = useState(0);
  const [refreshing, setRefreshing] = useState(false);
  useEffect(() => {
    installRemoteControlRealtime();
    if (!connected) return;
    let live = true;
    setRefreshing(true);
    void Promise.all([load(), thisComputerDeviceId().catch(() => null)])
      .then(([, id]) => {
        if (live) setLocal(id);
      })
      .finally(() => {
        if (live) setRefreshing(false);
      });
    return () => {
      live = false;
    };
  }, [connected, load, revision]);

  const computers = local
    ? computerDevicesOf(devices).filter(
        (device) => device.id.trim().toLowerCase() !== local.trim().toLowerCase(),
      )
    : [];
  const online = computers.filter((device) => device.online && device.remote_control);
  const available = connected && !error && local && loaded;
  const count = available ? online.length : 0;
  const selected = available ? online.find((device) => device.id === inspect) : undefined;
  useEffect(() => {
    if (inspect && !selected) setInspect(undefined);
  }, [inspect, selected]);
  const line = !connected
    ? "Waiting for a connection to Misty."
    : error || local === null
      ? "Couldn’t verify this computer or load your devices."
      : !available
        ? null
        : !computers.length
          ? "Sign in to Misty on another computer to see it here."
          : "Select an online computer to inspect its local sessions.";
  const panel = (
    <>
      <PopoverHeader close={!onCloseInspector} title="Computers" detail={`${count} connected`} />
      {line ? <PopoverText>{line}</PopoverText> : <PaneLoading inline label="Checking computers" />}
      {available && computers.length ? (
        <PopoverBody>
          {computers.map((device) => {
            const reachable = device.online && device.remote_control;
            return (
              <ListRow
                key={device.id}
                label={device.name || "Computer"}
                leading={Laptop}
                description={
                  !device.remote_control
                    ? "Remote control off"
                    : device.online
                      ? "Online"
                      : "Offline"
                }
                trailing={reachable ? <StateMark kind="online" /> : undefined}
                onOpen={
                  reachable
                    ? () => {
                        setOpen(false);
                        setInspect(device.id);
                      }
                    : undefined
                }
              />
            );
          })}
        </PopoverBody>
      ) : null}
      {syncSummary.totalItems > 0 ? (
        <Surface tone="faint" edge="hairline" radius="md" className="mt-2 p-2">
          <SyncStatusPanelContent close={false} />
        </Surface>
      ) : null}
      <PopoverActions>
        <Button
          variant="quiet"
          icon={RefreshCw}
          disabled={!connected || refreshing}
          onClick={() => setRevision((n) => n + 1)}
        >
          Refresh
        </Button>
        <Button
          variant="secondary"
          icon={Settings}
          onClick={() => {
            setOpen(false);
            onCloseInspector?.();
            openDevicesDialog("connections");
          }}
        >
          Manage computers
        </Button>
      </PopoverActions>
    </>
  );
  return (
    <>
      {onCloseInspector ? (
        panel
      ) : (
        <Popover
          open={open}
          onOpenChange={(next) => {
            setOpen(next);
            if (next && connected && !refreshing) setRevision((n) => n + 1);
          }}
        >
          <MenuTrigger
            kind="popover"
            label={`Computers, ${count} connected`}
            icon={Server}
            value={String(count)}
            chevron={false}
          />
          <PopoverContent size="md" side="top" align="end" aria-label="Computers">
            {panel}
          </PopoverContent>
        </Popover>
      )}
      {selected ? (
        <LiveHostDialog
          hostId={selected.id}
          name={selected.name}
          onClose={() => setInspect(undefined)}
        />
      ) : null}
    </>
  );
}
