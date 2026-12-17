// T3 Code ThreadSubagentsPanel.tsx and threadSubagentsPanel.logic.ts
// (3230a8a3, MIT © 2026 T3 Tools Inc.). A queued step is not a live turn.
// A nonce joins the exact prompt to the step. Never stop by thread alone.
import { workflowFamilyPort, type WorkflowFamily } from "@/shared/lib/workflow_family_port";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import type { SideChatTarget } from "@/features/agents/conversations/view/side_chat_drafts";
import { privateAgentChannel } from "@/features/agents/channel-threads/private_agent_channel";
import { threadAPI } from "@/features/agents/channel-threads/thread_api";
import { decodeBody } from "@/features/agents/channel-threads/thread_body";
import { useThreadStore } from "@/features/agents/channel-threads/thread_store";
import type {
  AgentThreadMessageRow,
  AgentThreadRow,
  PersonBody,
} from "@/features/agents/channel-threads/thread_types";
import { panelThread } from "./panel_thread";

function owned(row: AgentThreadRow | undefined, account: string) {
  return (
    row && !row.imported && !row.importing && row.main === false && row.maker_user_id === account
  );
}

export function workflowThread(target: SideChatTarget, threadId: string, identity: string) {
  if (!target.single || !target.writable) return;
  const row = panelThread(target, threadId, identity);
  return owned(row, target.account) ? row : undefined;
}

function promptFor(row: AgentThreadRow, account: string, messages: AgentThreadMessageRow[]) {
  if (!row.run_message_id || row.lease_user_id !== account || row.run_sender_user_id !== account)
    return;
  const matches = messages.filter((message) => message.id === row.run_message_id);
  const prompt = matches[0];
  if (
    matches.length !== 1 ||
    prompt.thread_id !== row.id ||
    prompt.kind !== "person" ||
    prompt.edited_at ||
    prompt.stopped_by ||
    prompt.sender_user_id !== account ||
    !prompt.client_nonce ||
    !/^auto_[0-9a-f-]{36}$/.test(prompt.client_nonce) ||
    messages.some(
      (other) =>
        (other !== prompt && other.client_nonce === prompt.client_nonce) ||
        (other.kind === "move" && other.seq > prompt.seq),
    )
  )
    return;
  const body = decodeBody<PersonBody>(prompt.body);
  if (body?.v !== 1 || typeof body.text !== "string" || !body.text.trim()) return;
  return { id: prompt.id, nonce: prompt.client_nonce, text: body.text };
}

export function currentWorkflowPrompt(target: SideChatTarget, identity: string) {
  const { threadId } = target.origin;
  const row = workflowThread(target, threadId, identity);
  const entry = useThreadStore.getState().threads[threadId];
  if (!row || !entry?.loaded || entry.error) return;
  return promptFor(
    row,
    target.account,
    entry.messages.map(({ row }) => row),
  );
}

export type WorkflowTask = { family: WorkflowFamily; promptId?: string };

export async function workflowTask(
  target: SideChatTarget,
  identity: string,
  signal: AbortSignal,
  expected?: WorkflowTask,
) {
  const { account, origin } = target;
  const { channelId, threadId, spaceId, agentId, projectId } = origin;
  const verify = () => {
    signal.throwIfAborted();
    if (!workflowThread(target, threadId, identity)) throw Error();
  };
  verify();
  const result = await spacesGateway.get().conversations(spaceId);
  verify();
  const matches = result.conversations.filter((row) => row.id === channelId);
  if (
    matches.length !== 1 ||
    matches[0].agent_id !== agentId ||
    (matches[0].project_id ?? "") !== projectId ||
    !privateAgentChannel(matches[0], spaceId, account)
  )
    throw Error();
  const prompt = currentWorkflowPrompt(target, identity);
  const family = await workflowFamilyPort.get()(
    { account, channelId, spaceId, threadId, prompt, verify },
    signal,
  );
  verify();
  if (!family) return;
  if (
    expected &&
    (family.id !== expected.family.id ||
      family.members.length !== expected.family.members.length ||
      family.members.some(
        (member, i) =>
          member.threadId !== expected.family.members[i]?.threadId ||
          member.branch !== expected.family.members[i]?.branch,
      ))
  )
    throw Error();
  const { threads } = await threadAPI.list(spaceId, channelId, undefined, signal);
  verify();
  for (const member of family.members) {
    const found = threads.filter((row) => row.id === member.threadId);
    if (
      found.length !== 1 ||
      !owned(found[0], account) ||
      found[0].conversation_id !== channelId ||
      found[0].space_id !== spaceId ||
      !workflowThread(target, member.threadId, identity)
    )
      throw Error();
  }
  const head = threads.find((row) => row.id === threadId);
  if (!head) throw Error();
  const task: WorkflowTask = { family };
  if (family.stepId && prompt && head.run_message_id === prompt.id) {
    const { messages } = await threadAPI.messages(
      spaceId,
      channelId,
      threadId,
      undefined,
      50,
      undefined,
      signal,
    );
    verify();
    const fresh = promptFor(head, account, messages);
    const current = currentWorkflowPrompt(target, identity);
    if (
      fresh?.id === prompt.id &&
      fresh.nonce === prompt.nonce &&
      fresh.text === prompt.text &&
      current?.id === prompt.id &&
      current.nonce === prompt.nonce &&
      current.text === prompt.text
    )
      task.promptId = prompt.id;
  }
  return task;
}
