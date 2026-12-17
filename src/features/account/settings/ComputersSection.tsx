import { Activity, Check, Laptop, Square, Star, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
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
  PaneLoading,
  Text,
  notify,
} from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { RemoteAccessRows } from "./RemoteAccessRows";
import type { AccountDeviceRow } from "@/features/account/api/account_types";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useHostsStore,
  type HostEngineSession,
  type HostRunInfo,
  type HostStatusResult,
  type HostStreamHandle,
  type HostSubscribeInitial,
} from "@/features/account/devices/remote_control";
import {
  hostAnswerApproval,
  hostStatus,
  hostStopTurn,
  hostSubscribe,
} from "@/features/account/devices/host_transport";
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
        if (!active) return;
        active = false;
        setStreaming(false);
        setStatus(null);
        setRuns([]);
        setEngines([]);
        setError("The connection closed. Check this computer again to see current activity.");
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
            {name || "Device"}
            {streaming ? <Badge className="ml-2">Live</Badge> : null}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          {error ? (
            <EmptyState title="Device couldn't be reached" line={error} />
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
    </>
  );
}
