import { useCallback, useEffect, useState } from "react";
import { Download, Network, RefreshCw, RotateCcw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  Input,
  PaneLoading,
  PropertyList,
  SettingsRow,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import { accountAPI } from "@features/account/api/api";
import type { AccountDeviceRow } from "@features/account/api/accountTypes";
import { sendHostRequest, useHostsStore } from "@features/account/devices/remoteControl";
import { hostStatus } from "@features/account/devices/hostTransport";
import type { HostStatusResult } from "@misty/agent-kit/host/hostTypes";
import { errorText } from "@shared/lib/format";

interface HostInfoReply {
  version?: string;
  os?: string;
  arch?: string;
  host_dir?: string;
  update_policy?: {
    auto_update?: boolean;
    channel?: "stable" | "rc";
    pinned_version?: string;
    deferred_until?: string;
  };
  update_status?: {
    last_checked_at?: string;
    available_version?: string;
    status?: string;
    error?: string;
  };
}

interface HostPortRow {
  process: string;
  pid: number;
  port: number;
  address: string;
}

export function ManageHostDialog({
  device,
  onClose,
  onRemove,
}: {
  device: AccountDeviceRow | null;
  onClose(): void;
  onRemove(device: AccountDeviceRow): void;
}) {
  const loadDevices = useHostsStore((s) => s.load);
  const [nameInput, setNameInput] = useState("");
  const [renaming, setRenaming] = useState(false);
  const [loading, setLoading] = useState(false);
  const [status, setStatus] = useState<HostStatusResult | null>(null);
  const [info, setInfo] = useState<HostInfoReply | null>(null);
  const [ports, setPorts] = useState<HostPortRow[]>([]);
  const [autoUpdate, setAutoUpdate] = useState(true);
  const [channel, setChannel] = useState<"stable" | "rc">("stable");
  const [pinnedVersion, setPinnedVersion] = useState("");
  const [savingPolicy, setSavingPolicy] = useState(false);
  const [restarting, setRestarting] = useState(false);

  const reachable = Boolean(
    device && (device.host_online ?? device.online) && device.remote_control && !device.revoked_at,
  );

  const refresh = useCallback(async () => {
    if (!device || !reachable) return;
    setLoading(true);
    try {
      const [st, inf, pts] = await Promise.allSettled([
        hostStatus(device.id),
        sendHostRequest<HostInfoReply>(device.id, "host.info", {}),
        sendHostRequest<{ ports?: HostPortRow[] }>(device.id, "host.ports", {}),
      ]);
      if (st.status === "fulfilled") setStatus(st.value);
      if (inf.status === "fulfilled") {
        setInfo(inf.value);
        setAutoUpdate(inf.value.update_policy?.auto_update ?? true);
        setChannel(inf.value.update_policy?.channel === "rc" ? "rc" : "stable");
        setPinnedVersion(inf.value.update_policy?.pinned_version ?? "");
      }
      if (pts.status === "fulfilled") setPorts(pts.value.ports ?? []);
    } finally {
      setLoading(false);
    }
  }, [device, reachable]);

  useEffect(() => {
    if (!device) return;
    setNameInput(device.name || "");
    setStatus(null);
    setInfo(null);
    setPorts([]);
    void refresh();
  }, [device, refresh]);

  if (!device) return null;

  const handleRename = async () => {
    const trimmed = nameInput.trim();
    if (!trimmed) return;
    setRenaming(true);
    try {
      await accountAPI.renameDevice(device.id, trimmed);
      await loadDevices();
      notify({ message: `Renamed computer to "${trimmed}".` });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setRenaming(false);
    }
  };

  const handleSaveUpdatePolicy = async (opts?: { force?: boolean; deferHours?: number }) => {
    setSavingPolicy(true);
    try {
      const deferred_until = opts?.deferHours
        ? new Date(Date.now() + opts.deferHours * 3600_000).toISOString()
        : "";
      await sendHostRequest(device.id, "host.update_policy.set", {
        auto_update: autoUpdate,
        channel,
        pinned_version: pinnedVersion.trim(),
        deferred_until,
        force: Boolean(opts?.force),
      });
      notify({
        message: opts?.force
          ? "Triggered update check on remote computer."
          : opts?.deferHours
            ? `Deferred updates on ${device.name || "computer"} for ${opts.deferHours}h.`
            : "Saved update & version settings on remote computer.",
      });
      await refresh();
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setSavingPolicy(false);
    }
  };

  const handleRestartHost = async () => {
    setRestarting(true);
    try {
      await sendHostRequest(device.id, "host.restart", {});
      notify({ message: `Sent restart signal to ${device.name || "computer"}.` });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setRestarting(false);
    }
  };

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <DialogTitle>Manage {device.name || "Computer"}</DialogTitle>
            <Badge tone={reachable ? "green" : undefined}>{reachable ? "Online" : "Offline"}</Badge>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="flex items-end gap-2">
            <Field label="Computer name" className="flex-1">
              <Input value={nameInput} onChange={(e) => setNameInput(e.target.value)} />
            </Field>
            <Button
              variant="secondary"
              disabled={renaming || !nameInput.trim() || nameInput.trim() === device.name}
              onClick={() => void handleRename()}
            >
              Rename
            </Button>
          </div>

          {loading ? (
            <PaneLoading label="Reading host details" inline />
          ) : (
            <PropertyList
              layout="grouped"
              items={[
                { label: "Platform", value: info ? `${info.os}/${info.arch}` : device.platform },
                { label: "Host version", value: info?.version ?? "Unknown" },
                { label: "Install record", value: info?.host_dir ?? "Not reachable" },
                {
                  label: "Running work",
                  value: status
                    ? `${status.running} agents, ${status.terminals} terminals, ${status.waiting} waiting`
                    : "Unavailable",
                },
                ...(info?.update_status?.status
                  ? [
                      {
                        label: "Last update check",
                        value: info.update_status.error
                          ? `Error: ${info.update_status.error}`
                          : info.update_status.available_version
                            ? `${info.update_status.status} (${info.update_status.available_version})`
                            : info.update_status.status,
                      },
                    ]
                  : []),
              ]}
            />
          )}

          {reachable ? (
            <>
              <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-3">
                <div className="flex items-center justify-between">
                  <Text size="meta" weight="medium">
                    Updates &amp; version
                  </Text>
                  <Button
                    size="sm"
                    variant="secondary"
                    icon={RotateCcw}
                    disabled={restarting}
                    onClick={() => void handleRestartHost()}
                  >
                    Restart host
                  </Button>
                </div>
                <SettingsRow
                  label="Auto-update this computer"
                  description="Keep Misty updated automatically on this host."
                >
                  <Switch checked={autoUpdate} onCheckedChange={setAutoUpdate} />
                </SettingsRow>
                <div className="grid grid-cols-2 gap-2">
                  <Field label="Release channel">
                    <ChoiceGroup<"stable" | "rc">
                      label="Release channel"
                      size="sm"
                      value={channel}
                      onChange={setChannel}
                      options={[
                        { value: "stable", label: "Stable" },
                        { value: "rc", label: "Release candidates" },
                      ]}
                    />
                  </Field>
                  <Field label="Pin specific version (optional)">
                    <Input
                      placeholder="e.g. 0.4.2 (blank = latest)"
                      value={pinnedVersion}
                      onChange={(e) => setPinnedVersion(e.target.value)}
                    />
                  </Field>
                </div>
                <div className="flex items-center justify-end gap-2">
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={savingPolicy}
                    onClick={() => void handleSaveUpdatePolicy({ deferHours: 24 })}
                  >
                    Defer 24h
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    icon={Download}
                    disabled={savingPolicy}
                    onClick={() => void handleSaveUpdatePolicy({ force: true })}
                  >
                    Force check now
                  </Button>
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={savingPolicy}
                    onClick={() => void handleSaveUpdatePolicy()}
                  >
                    Save policy
                  </Button>
                </div>
              </div>

              <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-3">
                <div className="flex items-center justify-between">
                  <div className="flex items-center gap-1.5">
                    <Text bare tone="muted">
                      <Network aria-hidden="true" />
                    </Text>
                    <Text size="meta" weight="medium">
                      Listening ports ({ports.length})
                    </Text>
                  </div>
                  <Button size="sm" variant="quiet" icon={RefreshCw} onClick={() => void refresh()}>
                    Refresh
                  </Button>
                </div>
                {ports.length === 0 ? (
                  <EmptyState
                    title="No listening TCP ports reported"
                    line="Open dev servers listening on this host appear here."
                  />
                ) : (
                  <PropertyList
                    layout="grouped"
                    label="Listening ports"
                    className="max-h-36 overflow-y-auto"
                    items={ports.map((p, idx) => ({
                      id: `${p.pid}-${p.port}-${idx}`,
                      label: `:${p.port}`,
                      value: `${p.process} (PID ${p.pid}), ${p.address}`,
                    }))}
                  />
                )}
              </div>
            </>
          ) : null}
        </DialogBody>
        <DialogFooter
          start={
            <Button
              variant="danger"
              icon={Trash2}
              onClick={() => {
                onClose();
                onRemove(device);
              }}
            >
              Remove computer
            </Button>
          }
        >
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
