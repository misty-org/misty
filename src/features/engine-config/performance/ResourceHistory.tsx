// T3's Resource History, narrowed to the existing person-only host
// counters. Never enumerate processes or include command lines in samples.
import { useEffect, useRef, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  Disclosure,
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
} from "@misty/ui";
import { DesktopSettingsSection as Section, DesktopSettingsRow as Row } from "@/features/settings";
import { readHostResources, type HostResources } from "@/native/host_resources";
import { formatBytes } from "@/shared/lib/format";

type Sample = HostResources & { time: number };
const periods = [
  { value: "1", label: "1 minute" },
  { value: "5", label: "5 minutes" },
  { value: "15", label: "15 minutes" },
];
const percent = (value: number) => value.toFixed(1) + "%";

export function ResourceHistory() {
  const [period, setPeriod] = useState("5");
  const [samples, setSamples] = useState<Sample[]>([]);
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
        const result = await readHostResources();
        if (!alive) return;
        const time = Date.now();
        setSamples((previous) =>
          [{ time, ...result }, ...previous.filter((item) => time - item.time < 900_000)].slice(
            0,
            180,
          ),
        );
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
  const current = samples[0];
  const recent = samples.filter(
    (item) => current && current.time - item.time < Number(period) * 60_000,
  );
  return (
    <Section
      title="Resource history"
      description="System-wide CPU and memory use, sampled every five seconds while this page is visible."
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
        </>
      )}
    </Section>
  );
}
