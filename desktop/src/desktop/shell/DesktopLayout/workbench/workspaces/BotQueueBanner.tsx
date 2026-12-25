import { RefreshCw, X } from "lucide-react";
import {
  Badge,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  Spinner,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import type { BotJobRecord } from "@misty/work/bots/bot_job_types";
import type { ReachableDeviceOption } from "@misty/work/devices/device_picker";
import { canonicalJsonStringify } from "@misty/work/host/canonical_json";
import { cancelQueuedMessage, type QueuedMessage } from "@misty/work/host/queued_messages";
import { apiRequest } from "@/api/client/request";
import { resolveAPIBase } from "@/api/deployment/api";
import type { StoredBotRecord } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { errorText } from "@/shared/lib/format";
import type { BotBusyQueueItem, BotReconnectingStatus, BotStopStatus } from "./bot_controller";
import { formatStopStatus } from "./use_bot_turns";

export function BotQueueBanner({
  bot,
  stopping,
  reconnecting,
  waitingQueue,
  interruptedJob,
  busyQueue,
  reachableOptions,
  deviceNameOf,
  onForceStop,
  onTellNow,
  onRemoveBusyItem,
  onContinueHere,
  onRefresh,
}: {
  bot: StoredBotRecord;
  stopping: BotStopStatus | null;
  reconnecting: BotReconnectingStatus | null;
  waitingQueue: readonly QueuedMessage[];
  interruptedJob: BotJobRecord | null;
  busyQueue: readonly BotBusyQueueItem[];
  reachableOptions: readonly ReachableDeviceOption[];
  deviceNameOf: (deviceId: string) => string;
  onForceStop: () => void;
  onTellNow: (text: string, itemId: string) => void;
  onRemoveBusyItem: (itemId: string) => void;
  onContinueHere: (job: BotJobRecord) => void;
  onRefresh: () => void;
}) {
  const eligibleAlternatives = reachableOptions.filter((opt) => opt.eligible);
  const stopText = formatStopStatus(stopping);

  async function moveEntryToDevice(entry: QueuedMessage, targetDeviceId: string) {
    try {
      const jobsApi = createBotJobsApi(apiRequest);
      const args = canonicalJsonStringify({
        session: bot.sessionId,
        text: entry.text,
        provider: bot.provider,
        model: bot.model || undefined,
        location: bot.locationOverride || undefined,
        instructions: bot.instructions || undefined,
      });
      const proof = await invoke<string>("auth_host_proof", {
        apiBase: await resolveAPIBase(),
        requestId: entry.id,
        targetDeviceId,
        op: "bot.message",
        args,
      });
      await jobsApi.moveQueueEntry(entry.id, {
        target_device_id: targetDeviceId,
        args,
        proof,
      });
      notify({ message: `Moved queued work to ${deviceNameOf(targetDeviceId)}.` });
      onRefresh();
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }

  async function stopWaitingForEntry(entry: QueuedMessage) {
    try {
      const jobsApi = createBotJobsApi(apiRequest);
      await jobsApi
        .stopWaitingQueueEntry(entry.id)
        .catch(() => cancelQueuedMessage(apiRequest, entry.id));
      onRefresh();
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }

  async function stopWaitingForInterrupted(job: BotJobRecord) {
    try {
      const jobsApi = createBotJobsApi(apiRequest);
      if (job.queue_entry_id) {
        await jobsApi.stopWaitingQueueEntry(job.queue_entry_id);
      } else {
        await jobsApi.stopJob(bot.botId, job.id, "owner_stopped_waiting");
      }
      onRefresh();
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }

  const waitingEntries = waitingQueue.filter((item) => item.state === "waiting");

  if (
    !stopText &&
    !reconnecting &&
    waitingEntries.length === 0 &&
    !interruptedJob &&
    busyQueue.length === 0
  ) {
    return null;
  }

  return (
    <div className="flex flex-col gap-2 px-4 py-2" data-slot="bot-queue-banners">
      {stopText && stopping ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          role="status"
          data-testid="bot-stopping-banner"
          className="flex items-center justify-between gap-3 px-3 py-2"
        >
          <div className="flex min-w-0 items-center gap-2">
            <Spinner />
            <Text size="meta" tone="waiting" wrap>
              {stopText}
            </Text>
          </div>
          {!stopping.escalated ? (
            <Button size="sm" variant="danger" onClick={onForceStop}>
              Force stop
            </Button>
          ) : null}
        </Surface>
      ) : null}

      {reconnecting ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          role="status"
          data-testid="bot-reconnecting-banner"
          className="flex items-center justify-between gap-3 px-3 py-2"
        >
          <div className="flex min-w-0 items-center gap-2">
            <Spinner />
            <Text size="meta" tone="waiting" wrap>
              {`Reconnecting to ${reconnecting.deviceLabel}`}
            </Text>
          </div>
          <Button size="sm" variant="quiet" icon={RefreshCw} onClick={onRefresh}>
            Check now
          </Button>
        </Surface>
      ) : null}

      {interruptedJob ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          role="status"
          data-testid="bot-interrupted-banner"
          className="flex items-center justify-between gap-3 px-3 py-2"
        >
          <Text size="meta" tone="waiting" wrap>
            {`Interrupted on ${deviceNameOf(interruptedJob.device_id)}`}
          </Text>
          <div className="flex shrink-0 items-center gap-2">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void stopWaitingForInterrupted(interruptedJob)}
            >
              {`Stop waiting for ${deviceNameOf(interruptedJob.device_id)}`}
            </Button>
            <Button size="sm" variant="primary" onClick={() => onContinueHere(interruptedJob)}>
              Continue here
            </Button>
          </div>
        </Surface>
      ) : null}

      {waitingEntries.map((entry) => {
        const targetLabel = deviceNameOf(entry.computerId);
        return (
          <Surface
            key={entry.id}
            tone="card"
            edge="hairline"
            state="waiting"
            radius="lg"
            role="status"
            data-testid={`bot-waiting-banner-${entry.id}`}
            className="flex items-center justify-between gap-3 px-3 py-2"
          >
            <div className="flex min-w-0 flex-col gap-0.5">
              <Text size="meta" weight="medium" tone="waiting">
                {`Waiting for ${targetLabel}`}
              </Text>
              {entry.text ? (
                <Text size="caption" tone="muted" wrap>
                  {entry.text}
                </Text>
              ) : null}
            </div>
            <div className="flex shrink-0 items-center gap-2">
              <Button size="sm" variant="quiet" onClick={() => void stopWaitingForEntry(entry)}>
                {`Stop waiting for ${targetLabel}`}
              </Button>
              {eligibleAlternatives.length > 0 ? (
                <DropdownMenu modal={false}>
                  <DropdownMenuTrigger asChild>
                    <Button size="sm" variant="secondary">
                      Choose another device
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end" width="sm" data-misty-layer-portal>
                    {eligibleAlternatives.map((option) => (
                      <MenuItem
                        key={option.device.device_id}
                        label={option.device.name || option.device.device_id}
                        onSelect={() => void moveEntryToDevice(entry, option.device.device_id)}
                      />
                    ))}
                  </DropdownMenuContent>
                </DropdownMenu>
              ) : null}
            </div>
          </Surface>
        );
      })}

      {busyQueue.length > 0 ? (
        <Surface
          tone="faint"
          edge="hairline"
          radius="lg"
          data-testid="bot-busy-queue"
          className="flex flex-col gap-1.5 p-2.5"
        >
          {busyQueue.map((item) => (
            <div key={item.id} className="flex items-center justify-between gap-2">
              <div className="flex min-w-0 items-center gap-2">
                <Badge variant="outline">
                  {item.mode === "new_job" ? "New job" : "Next pause"}
                </Badge>
                <Text size="meta" className="min-w-0 flex-1">
                  {item.text}
                </Text>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <Button size="sm" variant="secondary" onClick={() => onTellNow(item.text, item.id)}>
                  Tell it now
                </Button>
                <IconButton
                  size="sm"
                  label="Remove queued message"
                  onClick={() => onRemoveBusyItem(item.id)}
                >
                  <X />
                </IconButton>
              </div>
            </div>
          ))}
        </Surface>
      ) : null}
    </div>
  );
}
