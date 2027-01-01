import { useRef } from "react";
import { Meter, RowGroupSection, Text } from "@misty-ui/desktop";
import { machineUsage, type MachineSample } from "@misty/agent-kit/build/machines";
import { mebibytes, toMillis } from "./machineWords";
import { useMachineRead, type MachineChat } from "./useMachine";

const KEPT = 720;
const WIDTH = 300;
const HEIGHT = 48;

/** One measure over time, from empty at the bottom to full at the top. */
function HistoryLine({ shares, label }: { shares: number[]; label: string }) {
  if (shares.length < 2) return null;
  const at = (share: number, index: number) =>
    `${((index / (shares.length - 1)) * WIDTH).toFixed(1)} ${(HEIGHT - Math.min(1, Math.max(0, share)) * (HEIGHT - 2) - 1).toFixed(1)}`;
  const line = `M${shares.map(at).join("L")}`;
  return (
    <Text as="div" bare tone="working">
      <svg
        role="img"
        aria-label={label}
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        preserveAspectRatio="none"
        className="block h-12 w-full"
      >
        <path
          d={`${line}L${WIDTH} ${HEIGHT}L0 ${HEIGHT}Z`}
          fill="currentColor"
          fillOpacity="0.08"
        />
        <path
          d={line}
          fill="none"
          stroke="currentColor"
          strokeWidth="1.75"
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
    </Text>
  );
}

function Measure({
  name,
  value,
  shares,
  span,
}: {
  name: string;
  value: string;
  shares: number[];
  span: string;
}) {
  const now = shares[shares.length - 1] ?? 0;
  return (
    <div className="grid gap-1 px-3 py-2">
      <div className="flex items-baseline justify-between gap-2">
        <Text size="control">{name}</Text>
        <Text size="meta" tone="muted">
          {value}
        </Text>
      </div>
      <HistoryLine shares={shares} label={`${name} over ${span}`} />
      <Meter label={`${name} now`} share={now} />
    </div>
  );
}

function spanWords(samples: readonly MachineSample[]): string {
  const first = samples[0];
  const last = samples[samples.length - 1];
  if (!first || !last) return "";
  const minutes = Math.max(1, Math.round((toMillis(last.at) - toMillis(first.at)) / 60_000));
  if (minutes === 1) return "the last minute";
  return minutes < 90
    ? `the last ${minutes} minutes`
    : `the last ${Math.round(minutes / 60)} hours`;
}

/** How busy a chat's computer is and has been. */
export function MachineUsage({ chat, live }: { chat: MachineChat; live: boolean }) {
  const kept = useRef<{ chat: string; samples: MachineSample[] }>({ chat: "", samples: [] });
  const { conversation, host } = chat;
  const { data } = useMachineRead(
    live ? `usage ${host} ${conversation}` : null,
    async () => {
      const before = kept.current.chat === conversation ? kept.current.samples : [];
      const since = before[before.length - 1]?.at;
      const next = await machineUsage(
        { conversation, ...(since === undefined ? {} : { since }) },
        host,
      );
      const samples = [
        ...before,
        ...next.samples.filter((sample) => since === undefined || sample.at > since),
      ].slice(-KEPT);
      kept.current = { chat: conversation, samples };
      return { ...next, samples };
    },
    host ? 15_000 : 5_000,
    chat,
  );
  const last = data?.samples[data.samples.length - 1];
  if (!data || !last) return null;
  const span = spanWords(data.samples);
  const share = (value: number, of: number) => (of > 0 ? value / of : 0);
  return (
    <RowGroupSection title="Use" description={`Over ${span}`}>
      <Measure
        name="Processor"
        value={`${Math.round(last.cpu * 100)}% of ${data.cpus} CPUs`}
        shares={data.samples.map((sample) => sample.cpu)}
        span={span}
      />
      <Measure
        name="Memory"
        value={`${mebibytes(last.memory_mib)} of ${mebibytes(data.memory_mib)}`}
        shares={data.samples.map((sample) => share(sample.memory_mib, data.memory_mib))}
        span={span}
      />
      <Measure
        name="Disk"
        value={`${mebibytes(last.disk_mib)} of ${mebibytes(data.disk_mib)}`}
        shares={data.samples.map((sample) => share(sample.disk_mib, data.disk_mib))}
        span={span}
      />
    </RowGroupSection>
  );
}
