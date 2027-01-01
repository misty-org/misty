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
  RowGroupLabel,
  RowGroupSection,
  RowTools,
  StateMark,
  Surface,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  readHostProcesses,
  readHostResources,
  stopHostProcess,
  type HostProcessUsage,
  type HostResources,
} from "@api/native/hostResources";
import { formatBytes } from "@shared/lib/format";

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

  const agentCount = processes.filter((p) => p.kind === "agent").length;
  const shellCount = processes.filter((p) => p.kind === "shell").length;
  const vmCount = processes.filter((p) => p.kind === "vm").length;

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
    <>
      <section
        aria-label="System vitals"
        data-setting-label="Resource history"
        tabIndex={-1}
        className="grid min-w-0 gap-2 outline-none"
      >
        <RowGroupLabel
          title="System vitals"
          action={{
            label: "Refresh resource history",
            icon: RefreshCw,
            disabled: busy,
            onSelect: () => refresh.current(),
          }}
        />
        {error ? (
          <Text tone="muted">Resource usage is unavailable.</Text>
        ) : !current ? (
          <PaneLoading inline label="Reading resource usage" />
        ) : (
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <Surface tone="faint" edge="hairline" radius="lg" className="grid gap-2 p-3">
              <div className="flex items-center justify-between gap-2">
                <Text size="caption" tone="muted">
                  CPU
                </Text>
                <Text size="page" weight="semibold" className="tabular-nums">
                  {percent(current.cpuPercent)}
                </Text>
              </div>
              <Meter label="CPU usage" share={current.cpuPercent / 100} />
              <Text size="caption" tone="muted">
                {current.cpuCount} logical processors
              </Text>
            </Surface>

            <Surface tone="faint" edge="hairline" radius="lg" className="grid gap-2 p-3">
              <div className="flex items-center justify-between gap-2">
                <Text size="caption" tone="muted">
                  Memory
                </Text>
                <Text size="page" weight="semibold" className="tabular-nums">
                  {percent((100 * current.memoryUsed) / current.memoryTotal)}
                </Text>
              </div>
              <Meter label="Memory usage" share={current.memoryUsed / current.memoryTotal} />
              <Text size="caption" tone="muted">
                {formatBytes(current.memoryUsed)} of {formatBytes(current.memoryTotal)}
              </Text>
            </Surface>

            <Surface tone="faint" edge="hairline" radius="lg" className="grid gap-2 p-3">
              <div className="flex items-center justify-between gap-2">
                <Text size="caption" tone="muted">
                  Active workloads
                </Text>
                <StateMark kind="done" label="Healthy" />
              </div>
              <Text size="page" weight="semibold" className="tabular-nums">
                {processes.length} {processes.length === 1 ? "process" : "processes"}
              </Text>
              <Text size="caption" tone="muted">
                {agentCount} agents, {shellCount} shells, {vmCount} VMs
              </Text>
            </Surface>
          </div>
        )}
      </section>

      {current ? (
        <RowGroupSection title="Running processes" count={visibleProcesses.length}>
          <div className="flex flex-col gap-2 p-2">
            <div className="flex items-center justify-between gap-2">
              <ChoiceGroup<ProcessFilter>
                label="Process category"
                size="sm"
                value={filter}
                onChange={setFilter}
                options={[
                  { value: "all", label: `All (${processes.length})` },
                  { value: "agent", label: `Agents (${agentCount})` },
                  { value: "shell", label: `Shells (${shellCount})` },
                  { value: "vm", label: `VMs (${vmCount})` },
                ]}
              />
              <Text size="caption" tone="muted" className="tabular-nums">
                Updated {new Date(current.time).toLocaleTimeString()}
              </Text>
            </div>
            {visibleProcesses.length === 0 ? (
              <Text size="meta" tone="muted" className="px-2 py-2">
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
                    <TableRow key={proc.pid} className="group/row">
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
                          <RowTools reveal="hover">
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
                          </RowTools>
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
        </RowGroupSection>
      ) : null}

      {current ? (
        <Disclosure
          title={
            recent.length === 1
              ? "Resource sample history (1 sample)"
              : `Resource sample history (${recent.length} samples)`
          }
        >
          <div className="grid gap-3 pt-2">
            <div className="flex items-center justify-between gap-2">
              <Text size="meta" tone="muted">
                Last checked at {new Date(current.time).toLocaleTimeString()}
              </Text>
              <OptionSelect
                aria-label="Resource history period"
                value={period}
                options={periods}
                onValueChange={setPeriod}
              />
            </div>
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
                    <TableCell className="tabular-nums">
                      {new Date(item.time).toLocaleTimeString()}
                    </TableCell>
                    <TableCell className="tabular-nums">{percent(item.cpuPercent)}</TableCell>
                    <TableCell className="tabular-nums">{formatBytes(item.memoryUsed)}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        </Disclosure>
      ) : null}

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
  );
}
