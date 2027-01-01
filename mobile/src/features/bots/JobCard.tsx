import type { BotJobRecord, BotJobState } from "@misty/agent-kit/bots/botJobTypes";
import { formatDurationSeconds } from "@misty/agent-kit/bots/botJobWords";
import { formatDollarsCents } from "@misty/agent-kit/bots/botCardWords";
import { Badge, Button, GroupRow, Notice } from "@misty-ui/mobile";
import { Square } from "lucide-react-native";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { useDeviceName } from "./names";

export const jobStates: Record<
  BotJobState,
  { label: string; tone?: "green" | "amber" | "red" | "blue" }
> = {
  queued: { label: "Queued", tone: "amber" },
  running: { label: "Running", tone: "blue" },
  waiting: { label: "Needs you", tone: "amber" },
  completed: { label: "Completed", tone: "green" },
  interrupted: { label: "Interrupted", tone: "amber" },
  stopped: { label: "Stopped" },
  failed: { label: "Failed", tone: "red" },
  stuck: { label: "Stuck", tone: "red" },
};

export const jobIsOpen = ({ state }: BotJobRecord) =>
  state === "running" || state === "waiting" || state === "queued";

/** How long a job worked and what that cost, as far as Misty can tell. */
export const jobSpent = (seconds: number, cents: number | null) =>
  [
    `Working time ${formatDurationSeconds(seconds)}`,
    formatDollarsCents(cents) && `estimated cost ${formatDollarsCents(cents)}`,
  ]
    .filter(Boolean)
    .join(", ");

/** Stops a job that hasn't ended, with every agent it started. */
export function JobActions({ job }: { job: BotJobRecord }) {
  const { doing, problem, run } = useDoing();
  if (!jobIsOpen(job)) return null;
  return (
    <View className="gap-2 px-3">
      {problem ? <Notice tone="error" message={problem} /> : null}
      <Button
        size="lg"
        variant="danger"
        icon={Square}
        label="Stop job"
        busy={Boolean(doing)}
        onPress={() => void run("stop", () => useBots.getState().stopJob(job))}
      />
    </View>
  );
}

export function JobRow({ job, onPress }: { job: BotJobRecord; onPress: () => void }) {
  const nameOf = useDeviceName();
  const { label, tone } = jobStates[job.state];
  return (
    <GroupRow
      label={job.title || "Job"}
      line={[nameOf(job.device_id), new Date(job.created_at).toLocaleString()].join(", ")}
      lines={2}
      end={<Badge label={label} tone={tone} />}
      spoken={label}
      onPress={onPress}
    />
  );
}
