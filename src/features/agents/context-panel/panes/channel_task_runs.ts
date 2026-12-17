import { useContext, useMemo } from "react";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { useWorkspaceViewShown, spaceWindow } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import {
  useThreadStore,
  type ChannelEntry,
  type ThreadEntry,
} from "@/features/agents/channel-threads/thread_store";
import { threadPositions } from "@/features/agents/channel-threads/thread_moves";
import {
  SideChatAccess,
  type SideChatTarget,
} from "@/features/agents/conversations/view/side_chat_drafts";
import type { AgentSubagent } from "@/features/agents/runs/invocations/invocation_types";

interface Run {
  runId: string;
  messageId: string;
  subagents?: AgentSubagent[];
  live: boolean;
}

export interface ChannelTaskRuns {
  account: string;
  agentId: string;
  spaceId: string;
  channelId: string;
  runs: Run[];
  owns(parentId: string): boolean;
}

// The shared thread has a different store from the legacy local conversation.
// Its data can identify this user's turns, never grant access to a child run.
function ownRuns(target: SideChatTarget, channel?: ChannelEntry, entry?: ThreadEntry): Run[] {
  const { account, origin } = target;
  const { agentId, channelId, threadId, spaceId } = origin;
  const reference = channel?.referenceSession;
  if (
    !account ||
    !target.writable ||
    !agentId ||
    !channelId ||
    !spaceId ||
    !threadId ||
    account !== agentAccountId() ||
    account !== readAPIAccountId() ||
    isAPISessionTransitioning() ||
    spaceWindow().spaceId !== spaceId ||
    !channel ||
    !reference ||
    reference.accountId !== account ||
    reference.generation !== readAPISessionGeneration() ||
    !entry ||
    entry.place.threadId !== threadId ||
    [channel.place, entry.place].some(
      (place) =>
        place.agentId !== agentId ||
        place.channelId !== channelId ||
        place.spaceId !== spaceId ||
        place.projectId !== origin.projectId,
    ) ||
    !channel.threads.some(
      (row) => row.id === threadId && row.space_id === spaceId && row.conversation_id === channelId,
    )
  )
    return [];
  const groups = new Map<string, Run>();
  const { unsaid } = threadPositions(entry.messages);
  for (const { row, turn, nonce } of entry.messages) {
    if (
      row.kind !== "agent" ||
      row.thread_id !== threadId ||
      row.runner_user_id !== account ||
      unsaid.has(row.id) ||
      !turn?.invocationId
    )
      continue;
    groups.set(turn.invocationId, {
      runId: turn.invocationId,
      messageId: nonce,
      subagents: turn.message.subagents,
      live: !turn.done,
    });
  }
  for (const { invocationId, userId, mine, message } of Object.values(entry.live)) {
    if (!mine || !invocationId || userId !== account) continue;
    groups.set(invocationId, {
      runId: invocationId,
      messageId: message.id,
      subagents: message.subagents,
      live: true,
    });
  }
  return [...groups.values()];
}

export function useChannelTaskRuns(conversationId: string): ChannelTaskRuns | undefined {
  const target = useContext(SideChatAccess);
  const shown = useWorkspaceViewShown();
  const entry = useThreadStore((state) => target && state.threads[conversationId]);
  const channel = useThreadStore((state) => target && state.channels[target.origin.channelId]);
  return useMemo(() => {
    if (!target) return;
    const { agentId, channelId, threadId, spaceId } = target.origin;
    const visible = shown && threadId === conversationId;
    return {
      account: target.account,
      agentId,
      spaceId,
      channelId,
      runs: visible ? ownRuns(target, channel ?? undefined, entry ?? undefined) : [],
      owns(parentId: string) {
        const now = useThreadStore.getState();
        return (
          visible &&
          ownRuns(target, now.channels[channelId], now.threads[conversationId]).at(-1)?.runId ===
            parentId
        );
      },
    };
  }, [conversationId, shown, target, channel, entry]);
}
