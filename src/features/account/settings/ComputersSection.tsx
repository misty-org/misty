import { Activity, Check, History, Laptop, Square, Star, X } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ListRow,
  MenuItem,
  PropertyList,
  Switch,
  Text,
  notify,
} from "@misty/ui";
import {
  DesktopSettingsRow as Row,
  resolveSetting,
  useDevicePreferences,
} from "@/features/settings";
import {
  readHostRemoteControlAudit,
  setHostRemoteControl,
} from "@/features/account/devices/host_remote_control";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useHostsStore,
  type HostEngineSession,
  type HostRunInfo,
  type HostStatusResult,
  type HostStreamHandle,
  type HostSubscribeInitial,
  type RemoteAuditEntry,
} from "@/features/account/devices/remote_control";
import {
  hostAnswerApproval,
  hostStatus,
  hostStopTurn,
  hostSubscribe,
} from "@/features/account/devices/host_transport";
import { errorText } from "@/shared/lib/format";
import { isMobileApp } from "@/shared/platform/mobile";

function formatAuditTime(atMs: number): string {
  if (!atMs) return "";
  return new Date(atMs).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

function ControlLogDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const [entries, setEntries] = useState<RemoteAuditEntry[]>([]);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!open) return;
    setLoading(true);
    void readHostRemoteControlAudit(100)
      .then((list) => setEntries(list))
      .catch(() => setEntries([]))
      .finally(() => setLoading(false));
  }, [open]);

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent tone="page">
        <DialogHeader>
          <DialogTitle>Control log</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {!loading && entries.length === 0 ? (
            <EmptyState title="No remote control requests recorded on this computer yet" />
          ) : (
            <div className="flex flex-col">
              {entries.map((entry, index) => (
                <ListRow
                  key={`${entry.at_ms}-${index}`}
                  label={`${entry.op} (${entry.outcome})`}
                  description={entry.subject || entry.detail || entry.from_device_id}
                  trailing={
                    <Text size="meta" tone="muted">
                      {formatAuditTime(entry.at_ms)}
                    </Text>
                  }
                />
              ))}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function LiveHostDialog({
  hostId,
  name,
  onClose,
}: {
  hostId: string | null;
  name: string;
  onClose(): void;
}) {
  const [status, setStatus] = useState<HostStatusResult | null>(null);
  const [runs, setRuns] = useState<HostRunInfo[]>([]);
  const [engines, setEngines] = useState<HostEngineSession[]>([]);
  const [streaming, setStreaming] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!hostId) return;
    let active = true;
    let handle: HostStreamHandle<HostSubscribeInitial> | null = null;
    setError("");
    setStatus(null);
    setRuns([]);
    setEngines([]);
    setStreaming(false);

    void hostSubscribe(hostId, {
      onData: (event) => {
        if (!active) return;
        if (event.event === "runs.changed") {
          setStatus((prev) =>
            prev ? { ...prev, running: event.running, waiting: event.waiting } : prev,
          );
          setRuns(event.runs.runs);
          setEngines(event.runs.engines);
        }
      },
      onClose: () => {
        if (active) setStreaming(false);
      },
    })
      .then((stream) => {
        if (!active) {
          stream.close();
          return;
        }
        handle = stream;
        setStreaming(true);
        setStatus(stream.initial.status);
        setRuns(stream.initial.runs.runs);
        setEngines(stream.initial.runs.engines);
      })
      .catch(() => {
        if (!active) return;
        void hostStatus(hostId)
          .then((res) => {
            if (active) setStatus(res);
          })
          .catch((reason: unknown) => {
            if (active) setError(errorText(reason));
          });
      });

    return () => {
      active = false;
      handle?.close();
    };
  }, [hostId]);

  const waitingEngines = engines.filter((engine) => engine.waiting.length > 0);

  return (
    <Dialog open={Boolean(hostId)} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent tone="page">
        <DialogHeader>
          <DialogTitle>
            {name || "Computer"}
            {streaming ? <Badge className="ml-2">Live</Badge> : null}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          {error ? (
            <EmptyState title="Computer couldn't be reached" line={error} />
          ) : status ? (
            <>
              <PropertyList
                layout="grouped"
                items={[
                  { label: "Running agents", value: String(status.running) },
                  { label: "Waiting approvals", value: String(status.waiting) },
                  { label: "Open terminals", value: String(status.terminals) },
                  { label: "Available engines", value: String(status.engines) },
                ]}
              />
              {waitingEngines.length > 0 && hostId ? (
                <div className="flex flex-col gap-2">
                  {waitingEngines.map((engine) =>
                    engine.waiting.map((reqId) => (
                      <div
                        key={`${engine.session}-${reqId}`}
                        className="flex items-center justify-between gap-2"
                      >
                        <Text size="control" weight="medium">
                          {engine.request || `${engine.engine} approval`}
                        </Text>
                        <div className="flex shrink-0 items-center gap-1.5">
                          <Button
                            size="sm"
                            variant="primary"
                            icon={Check}
                            onClick={() =>
                              void hostAnswerApproval(hostId, {
                                session: engine.session,
                                request_id: reqId,
                                answer: { kind: "allow" },
                              }).catch((reason) =>
                                notify({ message: errorText(reason), tone: "error" }),
                              )
                            }
                          >
                            Allow
                          </Button>
                          <Button
                            size="sm"
                            variant="secondary"
                            icon={X}
                            onClick={() =>
                              void hostAnswerApproval(hostId, {
                                session: engine.session,
                                request_id: reqId,
                                answer: { kind: "deny" },
                              }).catch((reason) =>
                                notify({ message: errorText(reason), tone: "error" }),
                              )
                            }
                          >
                            Deny
                          </Button>
                        </div>
                      </div>
                    )),
                  )}
                </div>
              ) : null}
              {runs.length > 0 && hostId ? (
                <div className="flex flex-col">
                  {runs.map((run) => (
                    <ListRow
                      key={run.run_id}
                      label={run.request || run.agent || run.engine || "Agent run"}
                      description={run.state}
                      trailing={
                        run.state === "running" || run.state === "waiting" ? (
                          <Button
                            size="sm"
                            variant="quiet"
                            icon={Square}
                            onClick={() =>
                              void hostStopTurn(hostId, { run_id: run.run_id }).catch((reason) =>
                                notify({ message: errorText(reason), tone: "error" }),
                              )
                            }
                          >
                            Stop
                          </Button>
                        ) : undefined
                      }
                    />
                  ))}
                </div>
              ) : null}
            </>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ComputersSection() {
  const devices = useHostsStore((state) => state.devices);
  const activeHostId = useHostsStore((state) => state.activeHostId);
  const setActiveHost = useHostsStore((state) => state.setActiveHost);
  const load = useHostsStore((state) => state.load);
  const makeMain = useHostsStore((state) => state.makeMain);
  const prefs = useDevicePreferences((state) => state.state);
  const editPreference = useDevicePreferences((state) => state.edit);
  const allowRemote = prefs ? Boolean(resolveSetting(prefs, "remote.allow_control").value) : false;
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [logOpen, setLogOpen] = useState(false);
  const [inspecting, setInspecting] = useState<{ id: string; name: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const desktop = !isMobileApp();

  useEffect(() => {
    installRemoteControlRealtime();
    void load();
  }, [load]);

  const computers = computerDevicesOf(devices);

  const applyRemoteControl = async (enabled: boolean) => {
    setBusy(true);
    try {
      await setHostRemoteControl(enabled);
      await editPreference("remote.allow_control", enabled);
      setConfirmOpen(false);
    } catch (error) {
      notify({ message: errorText(error), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      {desktop ? (
        <>
          <Row
            label="Allow control from my other devices"
            description="Let your phone and other computers run agents and use terminals here"
          >
            <Switch
              aria-label="Allow control from my other devices"
              checked={Boolean(allowRemote)}
              disabled={busy}
              onCheckedChange={(next) => {
                if (next) setConfirmOpen(true);
                else void applyRemoteControl(false);
              }}
            />
          </Row>
          <Row
            label="Control log"
            description="Every remote control request received on this computer"
          >
            <Button variant="secondary" onClick={() => setLogOpen(true)}>
              <History />
              View log
            </Button>
          </Row>
        </>
      ) : null}
      {computers.map((computer) => (
        <Row
          key={computer.id}
          label={computer.name || "Computer"}
          description={
            [
              computer.is_main ? "Main computer" : computer.platform,
              activeHostId === computer.id ? "Active remote host" : null,
            ]
              .filter(Boolean)
              .join(", ")
          }
          menu={
            <>
              {computer.online && computer.remote_control ? (
                <MenuItem
                  icon={Activity}
                  label="Inspect live host"
                  onSelect={() =>
                    setInspecting({ id: computer.id, name: computer.name || "Computer" })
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
                    notify({ message: `Using ${computer.name || "Computer"} for remote actions` });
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
        </Row>
      ))}
      <Dialog open={confirmOpen} onOpenChange={(next) => (next ? undefined : setConfirmOpen(false))}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Allow control from your other devices?</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Your phone and other computers signed in to your account can run your agents here,
              answer approvals, use your terminals and read the folders your agents use.
            </Text>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={busy} onClick={() => setConfirmOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy} onClick={() => void applyRemoteControl(true)}>
              Turn on
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <ControlLogDialog open={logOpen} onClose={() => setLogOpen(false)} />
      <LiveHostDialog
        hostId={inspecting?.id ?? null}
        name={inspecting?.name ?? ""}
        onClose={() => setInspecting(null)}
      />
    </>
  );
}
