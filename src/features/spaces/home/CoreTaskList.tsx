import { useMemo } from "react";
import { Archive, Square } from "lucide-react";
import { Button, Surface, Text, notify } from "@misty/ui";
import { sendRealtimeMessage } from "@/api/realtime/realtime_extras";
import { useUserStore } from "@/features/account/core";
import { useHostedRunsStore } from "@/features/agents";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { orchestratorAPI, type SpaceCoreMessage } from "./home_api";
import { canStopCoreTask, collectCoreTasks, findIdleCoreChannels } from "./core_tasks";

export function CoreTaskList({
  spaceId,
  messages,
  conversations = [],
  onOpenChannel,
  onMutated,
}: {
  spaceId: string;
  messages: readonly SpaceCoreMessage[];
  conversations?: readonly SpaceConversation[];
  onOpenChannel?: (channelId: string) => void;
  onMutated?: () => void;
}) {
  const meId = useUserStore((s) => s.me?.id || s.accountId || "");
  const meName = useUserStore((s) => s.me?.username || "");
  const hostedRuns = useHostedRunsStore((s) => s.runs);
  const hostedThreadIds = useMemo(() => new Set(Object.keys(hostedRuns)), [hostedRuns]);

  const tasks = useMemo(() => collectCoreTasks(messages), [messages]);
  const idleChannels = useMemo(() => findIdleCoreChannels(conversations), [conversations]);

  if (tasks.length === 0 && idleChannels.length === 0) return null;

  const archiveChannel = async (channelId: string, title: string) => {
    try {
      await orchestratorAPI.setArchived(spaceId, channelId, true);
      notify({ message: `Archived #${title}.` });
      onMutated?.();
    } catch {
      notify({ message: `Couldn't archive #${title}.`, tone: "error" });
    }
  };

  return (
    <div className="flex flex-col gap-2">
      {tasks.length > 0 ? (
        <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-1.5 p-3">
          <Text size="meta" tone="muted" className="font-medium">
            Core tasks
          </Text>
          {tasks.slice(0, 12).map((task) => {
            const stoppable = canStopCoreTask(task, meId, meName, hostedThreadIds);
            return (
              <div
                key={task.taskId}
                className="flex items-center justify-between gap-2 rounded-md border border-border/50 px-2.5 py-1.5"
              >
                <Button
                  type="button"
                  variant="quiet"
                  size="sm"
                  justify="start"
                  onClick={() => {
                    requestOpenRoute(
                      `/spaces/${spaceId}/channels/${task.channelId}/threads/${task.threadId}`,
                    );
                    onOpenChannel?.(task.channelId);
                  }}
                  className="flex-1 text-left"
                >
                  <div className="min-w-0 flex flex-col">
                    <Text size="meta" weight="medium">
                      #{task.channelName}, {task.threadTitle}
                    </Text>
                    <Text size="caption" tone="muted">
                      {task.requestedBy}
                      {task.deviceLabel ? `, ${task.deviceLabel}` : ""}, {task.state}
                    </Text>
                  </div>
                </Button>
                {stoppable ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="quiet"
                    icon={Square}
                    aria-label="Stop task"
                    onClick={() =>
                      sendRealtimeMessage({ type: "agent_stop", thread_id: task.threadId })
                    }
                  >
                    Stop
                  </Button>
                ) : null}
              </div>
            );
          })}
        </Surface>
      ) : null}

      {idleChannels.length > 0 ? (
        <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-1.5 p-3">
          <Text size="meta" tone="muted" weight="medium">
            Idle agent channels (30+ days)
          </Text>
          {idleChannels.map((ch) => (
            <div key={ch.id} className="flex items-center justify-between gap-2">
              <Text size="meta" tone="muted" className="min-w-0 flex-1">
                #{ch.title}, idle {ch.idleDays} days
              </Text>
              <Button
                type="button"
                size="sm"
                variant="quiet"
                icon={Archive}
                onClick={() => void archiveChannel(ch.id, ch.title)}
              >
                Archive
              </Button>
            </div>
          ))}
        </Surface>
      ) : null}
    </div>
  );
}
