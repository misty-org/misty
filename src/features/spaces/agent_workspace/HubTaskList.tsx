import { useMemo } from "react";
import { Archive, Square } from "lucide-react";
import {
  Button,
  ListRow,
  RowGroup,
  RowGroupSection,
  RowTools,
  notify,
  type RowState,
} from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { stopCoreTask, useHostedRunsStore } from "@/features/agents";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hubAPI, type SpaceHubMessage } from "./hub_api";
import {
  canStopHubTask,
  collectHubTasks,
  findIdleHubChannels,
  type HubTaskState,
} from "./hub_tasks";

function taskRowState(state: HubTaskState): RowState {
  switch (state) {
    case "started":
      return { kind: "working", label: "Running" };
    case "queued":
    case "waiting":
      return { kind: "waiting", label: state === "queued" ? "Queued" : "Waiting for a device" };
    case "done":
      return { kind: "done", label: "Done" };
    case "failed":
    case "limited":
      return { kind: "failed", label: state === "failed" ? "Failed" : "Usage limit reached" };
    case "stopped":
      return { kind: "none" };
  }
}

export function HubTaskList({
  spaceId,
  messages,
  conversations = [],
  onOpenChannel,
  onMutated,
}: {
  spaceId: string;
  messages: readonly SpaceHubMessage[];
  conversations?: readonly SpaceConversation[];
  onOpenChannel?: (channelId: string) => void;
  onMutated?: () => void;
}) {
  const meId = useUserStore((s) => s.me?.id || s.accountId || "");
  const meName = useUserStore((s) => s.me?.username || "");
  const hostedRuns = useHostedRunsStore((s) => s.runs);
  const hostedThreadIds = useMemo(() => new Set(Object.keys(hostedRuns)), [hostedRuns]);

  const tasks = useMemo(() => collectHubTasks(messages), [messages]);
  const idleChannels = useMemo(() => findIdleHubChannels(conversations), [conversations]);

  if (tasks.length === 0 && idleChannels.length === 0) return null;

  const archiveChannel = async (channelId: string, title: string) => {
    try {
      await hubAPI.setArchived(spaceId, channelId, true);
      notify({ message: `Archived #${title}.` });
      onMutated?.();
    } catch {
      notify({ message: `Couldn't archive #${title}.`, tone: "error" });
    }
  };

  return (
    <>
      {tasks.length > 0 ? (
        <RowGroupSection title="Tasks" count={tasks.length}>
          <RowGroup>
            {tasks.slice(0, 12).map((task) => {
              const stoppable = canStopHubTask(task, meId, meName, hostedThreadIds);
              const details = [
                `#${task.channelName}`,
                `Requested by ${task.requestedBy}`,
                task.deviceLabel,
              ]
                .filter(Boolean)
                .join(", ");
              return (
                <ListRow
                  key={task.taskId}
                  label={task.threadTitle}
                  description={details}
                  state={taskRowState(task.state)}
                  onOpen={() => {
                    requestOpenRoute(
                      `/spaces/${spaceId}/channels/${task.channelId}/threads/${task.threadId}`,
                    );
                    onOpenChannel?.(task.channelId);
                  }}
                  trailing={
                    stoppable ? (
                      <RowTools>
                        <Button
                          variant="quiet"
                          size="sm"
                          icon={Square}
                          onClick={(event) => {
                            event.stopPropagation();
                            stopCoreTask(
                              { spaceId, channelId: task.channelId, threadId: task.threadId },
                              task.taskId,
                              task.requesterUserId,
                            );
                          }}
                        >
                          Stop
                        </Button>
                      </RowTools>
                    ) : undefined
                  }
                />
              );
            })}
          </RowGroup>
        </RowGroupSection>
      ) : null}

      {idleChannels.length > 0 ? (
        <RowGroupSection title="Idle agent channels" count={idleChannels.length}>
          <RowGroup>
            {idleChannels.map((ch) => (
              <ListRow
                key={ch.id}
                label={ch.title}
                description={`Idle for ${ch.idleDays} days`}
                trailing={
                  <Button
                    variant="quiet"
                    size="sm"
                    icon={Archive}
                    onClick={(event) => {
                      event.stopPropagation();
                      void archiveChannel(ch.id, ch.title);
                    }}
                  >
                    Archive
                  </Button>
                }
              />
            ))}
          </RowGroup>
        </RowGroupSection>
      ) : null}
    </>
  );
}
