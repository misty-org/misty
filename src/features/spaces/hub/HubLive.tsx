import { useMemo } from "react";
import {
  AgentFace,
  Button,
  EmptyState,
  ErrorState,
  ListRow,
  PaneLoading,
  RowGroup,
  RowGroupSection,
  RowGroupStack,
  Surface,
  Text,
  ThreadRow,
  ToolSuspense,
  lazyTool,
  notify,
  useTouch,
} from "@misty/ui";
import { AgentAvatar, usePersonalAgentsStore } from "@/features/agents";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { memberAgentsIn, useMemberAgents, doingLabel } from "@/features/spaces/list/member_agents";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useSignedInUserId } from "@/shared/lib/signed_in_account";
import { hubAPI } from "./hub_api";
import { findIdleHubChannels } from "./hub_tasks";
import {
  finishedToday,
  hiddenRuns,
  isWaiting,
  runningThreads,
  sharedFiles,
  type HubThreadRow,
} from "./hub_live";

const HubPane = lazyTool(() => import("./HubPane"));

export function HubLive({
  spaceId,
  hubChannelId,
  threads,
  error,
  onRetry,
  conversations,
  onArchived,
}: {
  spaceId: string;
  hubChannelId: string;
  threads: HubThreadRow[] | null;
  error: string;
  onRetry: () => void;
  conversations: SpaceConversation[];
  onArchived: () => void;
}) {
  const touch = useTouch();
  const me = useSignedInUserId() ?? "";
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const agents = usePersonalAgentsStore((state) => state.agents);
  const heard = useMemberAgents((state) => state.bySpace[spaceId]);
  const presence = useMemo(
    () => memberAgentsIn({ bySpace: { [spaceId]: heard ?? {} } }, spaceId),
    [spaceId, heard],
  );

  if (!threads) {
    return error ? (
      <ErrorState title="Agents couldn't load" line={error} action={{ label: "Try again", onClick: onRetry }} />
    ) : (
      <PaneLoading label="Loading agents" />
    );
  }

  const running = runningThreads(threads, hubChannelId);
  const hidden = hiddenRuns(presence, running, me);
  const clashes = sharedFiles(presence);
  const finished = finishedToday(threads, hubChannelId);
  const idle = findIdleHubChannels(conversations);
  const waiting = running.filter(isWaiting).length;

  const person = (id: string | null) => {
    if (!id) return "Someone";
    if (id === me) return "You";
    return members?.find((member) => member.user_id === id)?.name ?? "Someone";
  };
  const channelName = (id: string) => conversations.find((item) => item.id === id)?.title ?? "agent";
  const titleOf = (thread: HubThreadRow) => thread.title || `#${channelName(thread.conversation_id)}`;
  const face = (agentId: string | null) => (
    <AgentAvatar agent={agents.find((item) => item.id === agentId)} face />
  );
  const open = (thread: HubThreadRow) =>
    requestOpenRoute(
      `/spaces/${spaceId}/channels/${thread.conversation_id}/threads/${thread.id}`,
    );
  const whoRuns = (thread: HubThreadRow) =>
    `${person(thread.lease_user_id)} in #${channelName(thread.conversation_id)}`;

  const archive = async (channelId: string, title: string) => {
    try {
      await hubAPI.setArchived(spaceId, channelId, true);
      onArchived();
    } catch {
      notify({ message: `Couldn't archive #${title}.`, tone: "error" });
    }
  };

  if (!running.length && !hidden.length && !finished.length && !idle.length) {
    return <EmptyState title="No agents are working" />;
  }

  return (
    <RowGroupStack>
      {running.length || hidden.length ? (
        <Text size="meta" tone="muted">
          {[
            `${running.length + hidden.length} working`,
            waiting ? `${waiting} waiting for an answer` : "",
          ]
            .filter(Boolean)
            .join(", ")}
        </Text>
      ) : null}

      {clashes.map((clash) => (
        <Surface key={clash.file} tone="card" edge="hairline" radius="xl" className="px-3 py-2">
          <Text size="control" wrap>
            {`${clash.userIds.map(person).join(" and ")} both have agents changing ${clash.file}`}
          </Text>
        </Surface>
      ))}

      {touch && running.length ? (
        <RowGroup>
          {running.map((thread) => (
            <ThreadRow
              key={thread.id}
              face={face(thread.agent_id)}
              title={titleOf(thread)}
              line={whoRuns(thread)}
              state={isWaiting(thread) ? "waiting" : "working"}
              stateLabel={isWaiting(thread) ? "Needs an answer" : "Working"}
              onOpen={() => open(thread)}
            />
          ))}
        </RowGroup>
      ) : null}

      {!touch && running.length ? (
        <ToolSuspense label="Loading agents" what="Live">
          <div className="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-3">
            {running.map((thread) => (
              <HubPane
                key={thread.id}
                spaceId={spaceId}
                channelId={thread.conversation_id}
                agentId={thread.agent_id ?? ""}
                threadId={thread.id}
                title={titleOf(thread)}
                face={face(thread.agent_id)}
                who={whoRuns(thread)}
                waiting={isWaiting(thread)}
                mayAnswer={
                  thread.can_approve ||
                  thread.run_sender_user_id === me ||
                  thread.lease_user_id === me
                }
                onOpen={() => open(thread)}
              />
            ))}
          </div>
        </ToolSuspense>
      ) : null}

      {hidden.length ? (
        <RowGroupSection title="Private work">
          <RowGroup>
            {hidden.map(({ userId, agent }) => (
              <ThreadRow
                key={`${userId}:${agent.id}`}
                face={<AgentFace size="xs" mark="misty" />}
                title={agent.name}
                line={`${person(userId)}. ${doingLabel(agent.doing, agent.state)}`}
                state={agent.state === "needs-you" ? "waiting" : "working"}
              />
            ))}
          </RowGroup>
        </RowGroupSection>
      ) : null}

      {finished.length ? (
        <RowGroupSection title="Finished today" count={finished.length}>
          <RowGroup>
            {finished.slice(0, 12).map((thread) => (
              <ThreadRow
                key={thread.id}
                face={face(thread.agent_id)}
                title={titleOf(thread)}
                line={`#${channelName(thread.conversation_id)}`}
                state={
                  thread.last_outcome === "failed" || thread.last_outcome === "limited"
                    ? "failed"
                    : undefined
                }
                at={thread.last_outcome_at ?? undefined}
                onOpen={() => open(thread)}
              />
            ))}
          </RowGroup>
        </RowGroupSection>
      ) : null}

      {idle.length ? (
        <RowGroupSection title="Idle agent channels" count={idle.length}>
          <RowGroup>
            {idle.map((channel) => (
              <ListRow
                key={channel.id}
                label={channel.title}
                description={`Idle for ${channel.idleDays} days`}
                trailing={
                  <Button variant="quiet" size="sm" onClick={() => void archive(channel.id, channel.title)}>
                    Archive
                  </Button>
                }
              />
            ))}
          </RowGroup>
        </RowGroupSection>
      ) : null}
    </RowGroupStack>
  );
}
