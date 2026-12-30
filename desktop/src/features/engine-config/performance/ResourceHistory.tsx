import { useEffect, useMemo, useRef, useState } from "react";
import { RefreshCw, Skull, Square } from "lucide-react";
import {
  Badge,
  ChoiceGroup,
  ConfirmDeleteDialog,
  Disclosure,
  IconButton,
  Meter,
  OptionSelect,
  PaneLoading,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
  Text,
  notify,
} from "@misty/ui";
import { DesktopSettingsSection as Section, DesktopSettingsRow as Row } from "@/features/settings";
import {
  readHostProcesses,
  readHostResources,
  stopHostProcess,
  type HostProcessUsage,
  type HostResources,
} from "@/native/host_resources";
import { formatBytes } from "@/shared/lib/format";

type Sample = HostResources & { time: number };
type ProcessFilter = "all" | "agent" | "shell" | "vm";

const periods = [
  { value: "1", label: "1 minute" },
  { value: "5", label: "5 minutes" },
  { value: "15", label: "15 minutes" },
];
const percent = (value: number) => value.toFixed(1) + "%";

export function ResourceHistory() {
  const [period, setPeriod] = useState("5");
  const [filter, setFilter] = useState<ProcessFilter>("all");
  const [samples, setSamples] = useState<Sample[]>([]);
  const [processes, setProcesses] = useState<HostProcessUsage[]>([]);
  const [killing, setKilling] = useState<HostProcessUsage | null>(null);
  const [error, setError] = useState(false);
  const [busy, setBusy] = useState(true);
  const refresh = useRef(() => {});

  useEffect(() => {
    let alive = true;
    let pending = false;
    const sample = async () => {
      if (!alive || pending || document.hidden) return;
      pending = true;
      setBusy(true);
      try {
        const [result, procs] = await Promise.all([
          readHostResources(),
          readHostProcesses().catch(() => [] as HostProcessUsage[]),
        ]);
        if (!alive) return;
        const time = Date.now();
        setSamples((previous) =>
          [{ time, ...result }, ...previous.filter((item) => time - item.time < 900_000)].slice(
            0,
            180,
          ),
        );
        setProcesses(procs);
        setError(false);
      } catch {
        if (alive) setError(true);
      } finally {
        pending = false;
        if (alive) setBusy(false);
      }
    };
    const tick = () => void sample();
    refresh.current = tick;
    tick();
    const interval = window.setInterval(tick, 5_000);
    document.addEventListener("visibilitychange", tick);
    return () => {
      alive = false;
      window.clearInterval(interval);
      document.removeEventListener("visibilitychange", tick);
    };
  }, []);

  const visibleProcesses = useMemo(
    () => processes.filter((proc) => (filter === "all" ? true : proc.kind === filter)).slice(0, 40),
    [filter, processes],
  );

  const actProcess = async (proc: HostProcessUsage, force: boolean) => {
    try {
      await stopHostProcess(proc.pid, force);
      notify({ message: `${force ? "Killed" : "Stopped"} ${proc.name} (PID ${proc.pid}).` });
      refresh.current();
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : String(cause),
      });
    }
  };

  const current = samples[0];
  const recent = samples.filter(
    (item) => current && current.time - item.time < Number(period) * 60_000,
  );

  return (
    <Section
      title="Resource history"
      description="System-wide CPU and memory use plus per-process breakdown for agents, shells, and VMs."
      action={{
        label: "Refresh resource history",
        icon: RefreshCw,
        disabled: busy,
        onSelect: () => refresh.current(),
      }}
    >
      {error ? (
        <Text tone="muted">Resource usage is unavailable.</Text>
      ) : !current ? (
        <PaneLoading label="Reading resource usage" />
      ) : (
        <>
          <Row label="CPU" description={current.cpuCount + " logical processors"} stacked>
            <div className="flex w-full items-center gap-3">
              <Meter label="CPU usage" share={current.cpuPercent / 100} className="flex-1" />
              <Text className="tabular-nums">{percent(current.cpuPercent)}</Text>
            </div>
          </Row>
          <Row
            label="Memory"
            description={
              formatBytes(current.memoryUsed) + " of " + formatBytes(current.memoryTotal)
            }
            stacked
          >
            <div className="flex w-full items-center gap-3">
              <Meter
                label="Memory usage"
                share={current.memoryUsed / current.memoryTotal}
                className="flex-1"
              />
              <Text className="tabular-nums">
                {percent((100 * current.memoryUsed) / current.memoryTotal)}
              </Text>
            </div>
          </Row>

          <Row
            label="Running processes"
            description="Filter by category, stop gracefully, or force kill."
            stacked
          >
            <div className="flex w-full flex-col gap-2">
              <ChoiceGroup<ProcessFilter>
                label="Process category"
                size="sm"
                value={filter}
                onChange={setFilter}
                options={[
                  { value: "all", label: `All (${processes.length})` },
                  {
                    value: "agent",
                    label: `Agents (${processes.filter((p) => p.kind === "agent").length})`,
                  },
                  {
                    value: "shell",
                    label: `Shells (${processes.filter((p) => p.kind === "shell").length})`,
                  },
                  {
                    value: "vm",
                    label: `VMs (${processes.filter((p) => p.kind === "vm").length})`,
                  },
                ]}
              />
              {visibleProcesses.length === 0 ? (
                <Text size="meta" tone="muted">
                  No matching active processes.
                </Text>
              ) : (
                <Table aria-label="Running processes">
                  <TableHeader>
                    <TableRow>
                      <TableHead>Process</TableHead>
                      <TableHead>Type</TableHead>
                      <TableHead>CPU</TableHead>
                      <TableHead>Memory</TableHead>
                      <TableHead>Actions</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {visibleProcesses.map((proc) => (
                      <TableRow key={proc.pid}>
                        <TableCell>
                          <div className="flex flex-col">
                            <Text size="meta">{proc.name}</Text>
                            <Text size="caption" tone="muted" className="tabular-nums">
                              PID {proc.pid}
                            </Text>
                          </div>
                        </TableCell>
                        <TableCell>
                          <Badge
                            tone={
                              proc.kind === "agent"
                                ? "blue"
                                : proc.kind === "vm"
                                  ? "violet"
                                  : proc.kind === "shell"
                                    ? "green"
                                    : undefined
                            }
                          >
                            {proc.kind}
                          </Badge>
                        </TableCell>
                        <TableCell className="tabular-nums">{percent(proc.cpuPercent)}</TableCell>
                        <TableCell className="tabular-nums">
                          {formatBytes(proc.memoryBytes)}
                        </TableCell>
                        <TableCell>
                          {proc.stoppable ? (
                            <div className="flex items-center gap-1">
                              <IconButton
                                label={`Stop ${proc.name}`}
                                onClick={() => void actProcess(proc, false)}
                              >
                                <Square />
                              </IconButton>
                              <IconButton
                                label={`Force kill ${proc.name}`}
                                variant="danger"
                                onClick={() => setKilling(proc)}
                              >
                                <Skull />
                              </IconButton>
                            </div>
                          ) : (
                            <Text size="caption" tone="muted">
                              Core
                            </Text>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </div>
          </Row>

          <Row
            label="Sample period"
            description={"Last checked at " + new Date(current.time).toLocaleTimeString()}
          >
            <OptionSelect
              aria-label="Resource history period"
              value={period}
              options={periods}
              onValueChange={setPeriod}
            />
          </Row>
          <Disclosure title={recent.length === 1 ? "1 sample" : recent.length + " samples"}>
            <Table aria-label="Resource samples">
              <TableHeader>
                <TableRow>
                  <TableHead>Time</TableHead>
                  <TableHead>CPU</TableHead>
                  <TableHead>Memory</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {recent.map((item, i) => (
                  <TableRow key={item.time + "-" + i}>
                    <TableCell>{new Date(item.time).toLocaleTimeString()}</TableCell>
                    <TableCell>{percent(item.cpuPercent)}</TableCell>
                    <TableCell>{formatBytes(item.memoryUsed)}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </Disclosure>
          <ConfirmDeleteDialog
            open={Boolean(killing)}
            onOpenChange={(next) => !next && setKilling(null)}
            title={`Force kill ${killing?.name ?? "process"}?`}
            what={`PID ${killing?.pid ?? ""} will be terminated immediately (SIGKILL). Unsaved work in that process will be lost.`}
            confirmLabel="Force kill"
            onConfirm={async () => {
              if (!killing) return;
              const target = killing;
              setKilling(null);
              await actProcess(target, true);
            }}
          />
        </>
      )}
    </Section>
  );
}
