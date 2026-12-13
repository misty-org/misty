import {
  Check,
  Folder,
  Plus,
  RefreshCw,
  Square,
  Star,
  Terminal,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
  Badge,
  Button,
  ComputerRow,
  EmptyState,
  IconButton,
  LargeTitleHeader,
  ListRow,
  PaneLoading,
  PropertyList,
  PullToRefresh,
  StackPage,
  Surface,
  Text,
  notify,
  useStack,
} from "@misty/ui";
import {
  computerDevicesOf,
  hostAnswerApproval,
  hostOpenTerminal,
  hostStopTurn,
  hostSubscribe,
  installRemoteControlRealtime,
  sendHostRequest,
  useHostsStore,
  type HostEngineSession,
  type HostRunInfo,
  type HostStatusResult,
  type HostStreamHandle,
  type HostSubscribeInitial,
  type HostTerminalInfo,
} from "@/features/account";
import { errorText } from "@/shared/lib/format";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";
import { RemoteFolderScreen } from "./RemoteFolderScreen";
import { RemoteTerminalScreen } from "./RemoteTerminalScreen";

function folderLabel(path: string): string {
  const parts = path.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function ComputerDetailScreen({ deviceId }: { deviceId: string }) {
  const stack = useStack();
  const device = useHostsStore((state) => state.devices.find((item) => item.id === deviceId));
  const activeHostId = useHostsStore((state) => state.activeHostId);
  const setActiveHost = useHostsStore((state) => state.setActiveHost);
  const makeMain = useHostsStore((state) => state.makeMain);

  const [status, setStatus] = useState<HostStatusResult | null>(null);
  const [runs, setRuns] = useState<HostRunInfo[]>([]);
  const [engines, setEngines] = useState<HostEngineSession[]>([]);
  const [terminals, setTerminals] = useState<HostTerminalInfo[]>([]);
  const [streaming, setStreaming] = useState(false);
  const [checking, setChecking] = useState(false);
  const [promoting, setPromoting] = useState(false);
  const [openingTerminal, setOpeningTerminal] = useState(false);

  const inspect = async () => {
    if (!device?.online || !device.remote_control) return;
    setChecking(true);
    try {
      const result = await sendHostRequest<HostStatusResult>(device.id, "status.get", {});
      setStatus(result);
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setChecking(false);
    }
  };

  useEffect(() => {
    if (!device?.online || !device.remote_control) {
      setStreaming(false);
      return;
    }
    let active = true;
    let handle: HostStreamHandle<HostSubscribeInitial> | null = null;
    void hostSubscribe(device.id, {
      onData: (event) => {
        if (!active) return;
        if (event.event === "runs.changed") {
          setStatus((prev) =>
            prev ? { ...prev, running: event.running, waiting: event.waiting } : prev,
          );
          setRuns(event.runs.runs);
          setEngines(event.runs.engines);
        } else if (event.event === "terminal.closed") {
          setTerminals((prev) => prev.filter((item) => item.id !== event.id));
        } else if (event.event === "terminal.state") {
          setTerminals((prev) =>
            prev.map((item) =>
              item.id === event.id ? { ...item, title: event.title ?? item.title } : item,
            ),
          );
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
        setTerminals(stream.initial.terminals);
      })
      .catch(() => {
        if (active) void inspect();
      });

    return () => {
      active = false;
      handle?.close();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [device?.id, device?.online, device?.remote_control]);

  if (!device) {
    return (
      <StackPage>
        <MobilePageWrapper title="Computer">
          <EmptyState title="Computer is no longer signed in" />
        </MobilePageWrapper>
      </StackPage>
    );
  }

  const reachable = Boolean(device.online && device.remote_control);
  const folders = status?.folders ?? [];
  const waitingEngines = engines.filter((engine) => engine.waiting.length > 0);
  const isActiveTarget = activeHostId === device.id || (!activeHostId && device.is_main);

  const openNewTerminal = async () => {
    setOpeningTerminal(true);
    try {
      const opened = await hostOpenTerminal(device.id, { folder: folders[0] });
      setTerminals((prev) => (prev.some((t) => t.id === opened.id) ? prev : [...prev, opened]));
      stack?.push({
        key: `remote-term:${opened.id}`,
        title: opened.title || "Terminal",
        render: () => (
          <RemoteTerminalScreen hostId={device.id} terminalId={opened.id} title={opened.title} />
        ),
      });
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setOpeningTerminal(false);
    }
  };

  return (
    <StackPage>
      <MobilePageWrapper
        title={device.name || "Computer"}
        end={
          <div className="flex items-center gap-1.5">
            {streaming ? <Badge>Live</Badge> : null}
            {device.is_main ? <Badge>Main</Badge> : null}
          </div>
        }
      >
        <div className="flex flex-col gap-4 px-3 pt-2 pb-8">
          <PropertyList
            layout="grouped"
            items={[
              { label: "Platform", value: device.platform },
              {
                label: "Status",
                value: !device.remote_control
                  ? "Remote control off"
                  : device.online
                    ? "Online"
                    : "Asleep",
              },
              ...(status
                ? [
                    { label: "Running agents", value: String(status.running) },
                    { label: "Waiting approvals", value: String(status.waiting) },
                    { label: "Open terminals", value: String(status.terminals) },
                    { label: "Available engines", value: String(status.engines) },
                  ]
                : []),
            ]}
          />

          {reachable && waitingEngines.length > 0 ? (
            <div className="flex flex-col gap-2">
              <Text size="meta" tone="muted" className="px-1">
                Waiting for approval
              </Text>
              <Surface tone="card" radius="xl" className="flex flex-col gap-2 p-3">
                {waitingEngines.map((engine) =>
                  engine.waiting.map((reqId) => (
                    <div
                      key={`${engine.session}-${reqId}`}
                      className="flex flex-col gap-2"
                    >
                      <Text size="control" weight="medium">
                        {engine.request || `${engine.engine} approval`}
                      </Text>
                      <div className="flex items-center gap-2">
                        <Button
                          variant="primary"
                          size="sm"
                          icon={Check}
                          onClick={() =>
                            void hostAnswerApproval(device.id, {
                              session: engine.session,
                              request_id: reqId,
                              answer: { kind: "allow" },
                            })
                              .then(() => notify({ message: "Approved" }))
                              .catch((reason) =>
                                notify({ message: errorText(reason), tone: "error" }),
                              )
                          }
                        >
                          Allow
                        </Button>
                        <Button
                          variant="secondary"
                          size="sm"
                          icon={X}
                          onClick={() =>
                            void hostAnswerApproval(device.id, {
                              session: engine.session,
                              request_id: reqId,
                              answer: { kind: "deny" },
                            })
                              .then(() => notify({ message: "Denied" }))
                              .catch((reason) =>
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
              </Surface>
            </div>
          ) : null}

          {reachable && runs.length > 0 ? (
            <div className="flex flex-col gap-2">
              <Text size="meta" tone="muted" className="px-1">
                Active runs
              </Text>
              <Surface tone="card" radius="xl" className="flex flex-col overflow-hidden">
                {runs.map((run) => (
                  <ListRow
                    key={run.run_id}
                    label={run.request || run.agent || run.engine || "Agent run"}
                    description={run.state}
                    trailing={
                      run.state === "running" || run.state === "waiting" ? (
                        <Button
                          variant="quiet"
                          size="sm"
                          icon={Square}
                          onClick={() =>
                            void hostStopTurn(device.id, { run_id: run.run_id })
                              .then(() => notify({ message: "Stop requested" }))
                              .catch((reason) =>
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
              </Surface>
            </div>
          ) : null}

          {reachable ? (
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between px-1">
                <Text size="meta" tone="muted">
                  Terminals
                </Text>
                <Button
                  variant="quiet"
                  size="sm"
                  icon={Plus}
                  disabled={openingTerminal}
                  onClick={() => void openNewTerminal()}
                >
                  New terminal
                </Button>
              </div>
              {terminals.length > 0 ? (
                <Surface tone="card" radius="xl" className="flex flex-col overflow-hidden">
                  {terminals.map((term) => (
                    <ListRow
                      key={term.id}
                      leading={Terminal}
                      label={term.title || "Terminal"}
                      description={term.folder ? folderLabel(term.folder) : undefined}
                      onClick={() =>
                        stack?.push({
                          key: `remote-term:${term.id}`,
                          title: term.title || "Terminal",
                          render: () => (
                            <RemoteTerminalScreen
                              hostId={device.id}
                              terminalId={term.id}
                              title={term.title}
                            />
                          ),
                        })
                      }
                    />
                  ))}
                </Surface>
              ) : null}
            </div>
          ) : null}

          {reachable && folders.length > 0 ? (
            <div className="flex flex-col gap-2">
              <Text size="meta" tone="muted" className="px-1">
                Active project folders
              </Text>
              <Surface tone="card" radius="xl" className="flex flex-col overflow-hidden">
                {folders.map((folder) => (
                  <ListRow
                    key={folder}
                    leading={Folder}
                    label={folderLabel(folder)}
                    description={folder}
                    onClick={() =>
                      stack?.push({
                        key: `remote-dir:${folder}`,
                        title: folderLabel(folder),
                        render: () => <RemoteFolderScreen hostId={device.id} path={folder} />,
                      })
                    }
                  />
                ))}
              </Surface>
            </div>
          ) : null}

          <div className="flex flex-col gap-2">
            {reachable ? (
              <Button
                variant="secondary"
                icon={RefreshCw}
                disabled={checking}
                onClick={() => void inspect()}
              >
                Refresh live status
              </Button>
            ) : null}

            {reachable && !isActiveTarget ? (
              <Button
                variant="secondary"
                onClick={() => {
                  setActiveHost(device.id);
                  notify({ message: `Using ${device.name || "Computer"} for remote actions` });
                }}
              >
                Use for remote actions
              </Button>
            ) : null}

            {!device.is_main ? (
              <Button
                variant="primary"
                icon={Star}
                disabled={promoting}
                onClick={() => {
                  setPromoting(true);
                  void makeMain(device.id)
                    .then(() =>
                      notify({ message: `${device.name || "Computer"} is now your main computer` }),
                    )
                    .catch((reason) => notify({ message: errorText(reason), tone: "error" }))
                    .finally(() => setPromoting(false));
                }}
              >
                Make main computer
              </Button>
            ) : null}
          </div>
        </div>
      </MobilePageWrapper>
    </StackPage>
  );
}

export function ComputersScreen() {
  const stack = useStack();
  const devices = useHostsStore((state) => state.devices);
  const loaded = useHostsStore((state) => state.loaded);
  const error = useHostsStore((state) => state.error);
  const load = useHostsStore((state) => state.load);

  useEffect(() => {
    installRemoteControlRealtime();
    void load();
  }, [load]);

  const computers = computerDevicesOf(devices);

  return (
    <StackPage className="flex flex-col">
      <LargeTitleHeader
        title="Computers"
        actions={
          <IconButton label="Refresh computers" onClick={() => void load()}>
            <RefreshCw />
          </IconButton>
        }
      />
      <PullToRefresh onRefresh={() => void load()} className="min-h-0 flex-1 px-3 pb-4">
        {!loaded ? (
          <PaneLoading
            label="Loading computers"
            what="your computers"
            error={error || null}
            onRetry={() => void load()}
          />
        ) : computers.length === 0 ? (
          <EmptyState title="No computers signed in" />
        ) : (
          <div className="flex flex-col gap-2">
            <Text size="meta" tone="muted" className="px-2 pt-1">
              Your computers
            </Text>
            {computers.map((computer) => {
              const platform = computer.platform.toLowerCase().includes("win") ? "windows" : "mac";
              const line = [
                computer.is_main ? "Main" : null,
                !computer.remote_control
                  ? "Remote control off"
                  : computer.online
                    ? "Online"
                    : "Asleep",
              ]
                .filter(Boolean)
                .join(", ");
              return (
                <ComputerRow
                  key={computer.id}
                  platform={platform}
                  name={computer.name || "Computer"}
                  line={line}
                  asleep={!computer.online}
                  onOpen={() =>
                    stack?.push({
                      key: `computer:${computer.id}`,
                      title: computer.name || "Computer",
                      render: () => <ComputerDetailScreen deviceId={computer.id} />,
                    })
                  }
                />
              );
            })}
          </div>
        )}
      </PullToRefresh>
    </StackPage>
  );
}
