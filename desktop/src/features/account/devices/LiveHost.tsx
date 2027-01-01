import { Check, Square, X } from "lucide-react";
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
  PropertyList,
  Text,
  notify,
} from "@misty-ui/desktop";
import type {
  HostEngineSession,
  HostRunInfo,
  HostStatusResult,
  HostStreamHandle,
  HostSubscribeInitial,
} from "@misty/agent-kit/host/hostTypes";
import { answerRefusal } from "./answerRefusal";
import { hostAnswerApproval, hostStatus, hostStopTurn, hostSubscribe } from "./hostTransport";
import { errorText } from "@shared/lib/format";

export function useLiveHost(hostId: string | null) {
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

  return { status, runs, engines, streaming, error };
}

export function LiveHostPanel({
  hostId,
  name,
  onClose,
  live,
}: {
  hostId: string | null;
  name: string;
  onClose(): void;
  live: ReturnType<typeof useLiveHost>;
}) {
  const { status, runs, engines, streaming, error } = live;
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
                                notify({ message: answerRefusal(name, reason), tone: "error" }),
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
                                notify({ message: answerRefusal(name, reason), tone: "error" }),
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
