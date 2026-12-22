import { useMemo, useState } from "react";
import { Monitor, RefreshCw, Smartphone, Star, Trash2 } from "lucide-react";
import {
  Button,
  ConfirmDeleteDialog,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  Mark,
  MenuSeparator,
  Text,
  Tooltip,
  hasMark,
  notify,
} from "@misty/ui";
import {
  listUnifiedDevices,
  useHostsStore,
  type UnifiedDevice,
} from "@/features/account";
import { accountAPI } from "@/features/account/api/api";
import { useEnginesList } from "@/features/agents/engines/engines_api";
import { errorText } from "@/shared/lib/format";
import { useCurrentDeviceId } from "./workbench/bot_registry";

/**
 * Centralized Devices popover mounted directly above the Settings icon.
 * Single truthful state: signed-in sessions on `misty-server`.
 * No `local` vs `remote` split and no "Sign in another device" button.
 */
export function DevicesMenu() {
  const rawDevices = useHostsStore((state) => state.devices);
  const loadDevices = useHostsStore((state) => state.load);
  const currentDeviceId = useCurrentDeviceId();
  const engines = useEnginesList().data;

  const [open, setOpen] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [selected, setSelected] = useState<UnifiedDevice | null>(null);
  const [revokeTarget, setRevokeTarget] = useState<UnifiedDevice | null>(null);
  const [busy, setBusy] = useState(false);

  const devices = useMemo(
    () => listUnifiedDevices(rawDevices, currentDeviceId),
    [rawDevices, currentDeviceId],
  );

  const refresh = async () => {
    setRefreshing(true);
    try {
      await loadDevices();
    } finally {
      setRefreshing(false);
    }
  };

  const makeMain = async (device: UnifiedDevice) => {
    setBusy(true);
    try {
      await accountAPI.makeMainDevice(device.id);
      await loadDevices();
      notify({ message: `${device.name} is now your main device.` });
      setSelected((prev) => (prev?.id === device.id ? { ...prev, isMain: true } : prev));
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusy(false);
    }
  };

  const revoke = async (device: UnifiedDevice) => {
    setBusy(true);
    try {
      await accountAPI.removeDevice(device.id);
      await loadDevices();
      notify({ message: `Revoked ${device.name}. Context stays safely on the server.` });
      setRevokeTarget(null);
      setSelected((prev) => (prev?.id === device.id ? null : prev));
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusy(false);
    }
  };

  const installedEngineMarks = useMemo(() => {
    if (!engines?.length) return [];
    return engines
      .filter((e) => e.id && hasMark(`engine:${e.id}`))
      .map((e) => ({ id: e.id, name: e.name || e.id }));
  }, [engines]);

  return (
    <>
      <DropdownMenu
        open={open}
        onOpenChange={(next) => {
          setOpen(next);
          if (next) void refresh();
        }}
        modal={false}
      >
        <Tooltip content="Devices">
          <DropdownMenuTrigger asChild>
            <IconButton label="Devices" aria-pressed={open}>
              <Monitor />
            </IconButton>
          </DropdownMenuTrigger>
        </Tooltip>
        <DropdownMenuContent side="right" align="end" width="md" data-misty-layer-portal>
          <div className="flex items-center justify-between gap-2 px-2 py-1.5">
            <Text size="meta" weight="semibold">
              Devices
            </Text>
            <IconButton
              size="sm"
              label="Refresh devices"
              disabled={refreshing}
              onClick={() => void refresh()}
            >
              <RefreshCw />
            </IconButton>
          </div>
          <MenuSeparator />
          {devices.length === 0 ? (
            <div className="px-2 py-2.5">
              <Text size="caption" tone="muted" wrap>
                No signed-in devices found.
              </Text>
            </div>
          ) : (
            <div className="flex flex-col gap-0.5 p-1">
              {devices.map((device) => {
                const Icon = device.isComputer ? Monitor : Smartphone;
                return (
                  <button
                    key={device.id}
                    type="button"
                    onClick={() => {
                      setOpen(false);
                      setSelected(device);
                    }}
                    className="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-control-hover"
                  >
                    <div className="flex min-w-0 items-center gap-2">
                      <span
                        aria-hidden="true"
                        className={
                          device.online
                            ? "size-1.5 shrink-0 rounded-full bg-tone-green"
                            : "size-1.5 shrink-0 rounded-full bg-ink-muted opacity-50"
                        }
                      />
                      <Icon aria-hidden="true" className="size-3.5 shrink-0 text-cream-muted" />
                      <Text size="control" className="truncate">
                        {device.name}
                      </Text>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      {device.isCurrent && installedEngineMarks.length > 0 ? (
                        <span className="flex items-center gap-1">
                          {installedEngineMarks.slice(0, 4).map((e) => (
                            <Mark key={e.id} of={`engine:${e.id}`} size="0.85em" />
                          ))}
                        </span>
                      ) : null}
                      <Text size="caption" tone="muted">
                        {device.isCurrent
                          ? "This device"
                          : device.online
                            ? "Online"
                            : "Offline"}
                      </Text>
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </DropdownMenuContent>
      </DropdownMenu>

      <Dialog open={Boolean(selected)} onOpenChange={(next) => !next && setSelected(null)}>
        {selected ? (
          <DialogContent className="max-w-sm">
            <DialogHeader>
              <DialogTitle className="flex items-center gap-2">
                {selected.isComputer ? (
                  <Monitor className="size-4 text-cream-muted" />
                ) : (
                  <Smartphone className="size-4 text-cream-muted" />
                )}
                <span>{selected.name}</span>
              </DialogTitle>
              <DialogDescription>
                {selected.isCurrent
                  ? "This signed-in device"
                  : selected.online
                    ? "Online signed-in device"
                    : "Offline signed-in device"}
              </DialogDescription>
            </DialogHeader>

            <div className="flex flex-col gap-2.5 py-2">
              <div className="flex items-center justify-between gap-2">
                <Text size="meta" tone="muted">
                  Type
                </Text>
                <Text size="meta">{selected.isComputer ? "Computer" : "Phone"}</Text>
              </div>
              <div className="flex items-center justify-between gap-2">
                <Text size="meta" tone="muted">
                  Platform
                </Text>
                <Text size="meta">
                  {selected.platform === "macos"
                    ? "macOS"
                    : selected.platform === "ios"
                      ? "iOS"
                      : selected.platform.charAt(0).toUpperCase() + selected.platform.slice(1)}
                </Text>
              </div>
              <div className="flex items-center justify-between gap-2">
                <Text size="meta" tone="muted">
                  Status
                </Text>
                <span className="flex items-center gap-1.5">
                  <span
                    aria-hidden="true"
                    className={
                      selected.online
                        ? "size-1.5 rounded-full bg-tone-green"
                        : "size-1.5 rounded-full bg-ink-muted opacity-50"
                    }
                  />
                  <Text
                    size="meta"
                    className={selected.online ? "text-tone-green" : "text-cream-muted"}
                  >
                    {selected.isCurrent
                      ? "This device"
                      : selected.online
                        ? "Online"
                        : "Offline"}
                  </Text>
                </span>
              </div>
              {selected.isCurrent && installedEngineMarks.length > 0 ? (
                <div className="flex items-center justify-between gap-2">
                  <Text size="meta" tone="muted">
                    Engines
                  </Text>
                  <div className="flex items-center gap-1.5">
                    {installedEngineMarks.map((e) => (
                      <Tooltip key={e.id} content={e.name}>
                        <span className="flex items-center">
                          <Mark of={`engine:${e.id}`} size="1em" />
                        </span>
                      </Tooltip>
                    ))}
                  </div>
                </div>
              ) : null}
            </div>

            <DialogFooter className="mt-2 justify-between border-t border-charcoal-border pt-3 sm:justify-between">
              {selected.isComputer && !selected.isMain ? (
                <Button
                  size="sm"
                  variant="secondary"
                  icon={Star}
                  disabled={busy}
                  onClick={() => void makeMain(selected)}
                >
                  Make main
                </Button>
              ) : (
                <span />
              )}
              <Button
                size="sm"
                variant="danger"
                icon={Trash2}
                disabled={busy}
                onClick={() => setRevokeTarget(selected)}
              >
                Revoke device
              </Button>
            </DialogFooter>
          </DialogContent>
        ) : null}
      </Dialog>

      <ConfirmDeleteDialog
        open={Boolean(revokeTarget)}
        onOpenChange={(next) => {
          if (!next) setRevokeTarget(null);
        }}
        title={revokeTarget ? `Revoke “${revokeTarget.name}”?` : "Revoke device?"}
        what="This signs out and removes the device from your account. Workspaces and Bots bound to it become read-only until you swap devices — no server context is lost."
        confirmLabel="Revoke device"
        onConfirm={async () => {
          if (revokeTarget) await revoke(revokeTarget);
        }}
      />
    </>
  );
}
