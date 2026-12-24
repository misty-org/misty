import type { BotJobRecord, BotJobState } from "@misty/work/bots/bot_job_types";
import { formatDurationSeconds } from "@misty/work/bots/bot_job_words";
import { formatDollarsCents } from "@misty/work/bots/bot_card_words";
import { Badge, Button, GroupRow, Notice, Text } from "@misty/ui-native";
import { Square } from "lucide-react-native";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useBots } from "@/model/bot_store";
import { useDeviceName } from "./names";

export const jobStates: Record<BotJobState, { label: string; tone?: "green" | "amber" | "red" | "blue" }> = {
  queued: { label: "Queued", tone: "amber" },
  running: { label: "Running", tone: "blue" },
  waiting: { label: "Needs you", tone: "amber" },
  completed: { label: "Completed", tone: "green" },
  interrupted: { label: "Interrupted", tone: "amber" },
  stopped: { label: "Stopped" },
  failed: { label: "Failed", tone: "red" },
  stuck: { label: "Stuck", tone: "red" },
};

export const jobIsOpen = ({ state }: BotJobRecord) => state === "running" || state === "waiting" || state === "queued";

/** How long a job worked and what that cost, as far as Misty can tell. */
export const jobSpent = (seconds: number, cents: number | null) => [`Working time ${formatDurationSeconds(seconds)}`, formatDollarsCents(cents) && `estimated cost ${formatDollarsCents(cents)}`].filter(Boolean).join(", ");

/** What to do about a job that hasn't ended: stop it, or stop waiting for the computer it was cut off on. */
export function JobActions({ job }: { job: BotJobRecord }) {
  const nameOf = useDeviceName();
  const { doing, problem, run } = useDoing();
  const interrupted = job.state === "interrupted";
  if (!interrupted && !jobIsOpen(job)) return null;
  return (
    <View className="gap-2 px-3">
      {problem ? <Notice tone="error" message={problem} /> : null}
      {interrupted ? <Text size="meta" tone="waiting" className="px-1">{`It was cut off on ${nameOf(job.device_id)}. It isn't moved to another computer on its own: continue it from the chat.`}</Text> : null}
      <Button
        size="lg"
        variant={interrupted ? "secondary" : "danger"}
        icon={Square}
        label={interrupted ? `Stop waiting for ${nameOf(job.device_id)}` : "Stop job"}
        busy={Boolean(doing)}
        onPress={() => void run("stop", () => (interrupted ? useBots.getState().stopWaiting(job) : useBots.getState().stopJob(job)))}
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
