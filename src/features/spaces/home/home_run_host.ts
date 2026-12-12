import type { OrchestratorRunHost } from "@misty/sdk";
import { spacesAPI } from "@/features/spaces/api/api";
import {
  decodeBody,
  sendThreadMessage,
  threadAPI,
  type PersonBody,
  type ThreadPlace,
  type TurnBody,
} from "@/features/agents";

async function resolveChannelPlace(
  spaceId: string,
  channelId: string,
  threadId?: string,
  threadTitle?: string,
): Promise<{ place: ThreadPlace; agentId: string }> {
  const { conversations } = await spacesAPI.conversations(spaceId);
  const conv = conversations.find((c) => c.id === channelId);
  if (!conv) {
    throw new Error(`Channel ${channelId} not found in Space ${spaceId}.`);
  }
  if (conv.kind !== "agent" || !conv.agent_id) {
    throw new Error(`Channel "${conv.title}" is not an agent channel.`);
  }
  const projectId = conv.project_id ?? "";
  let resolvedThreadId = threadId;
  if (!resolvedThreadId) {
    if (threadTitle) {
      const created = await threadAPI.create(spaceId, channelId, {
        open: true,
        title: threadTitle.trim().slice(0, 200),
      });
      resolvedThreadId = created.id;
    } else {
      const { threads } = await threadAPI.list(spaceId, channelId);
      const main = threads.find((t) => t.main) ?? threads[0];
      if (main) {
        resolvedThreadId = main.id;
      } else {
        const created = await threadAPI.create(spaceId, channelId, { open: true });
        resolvedThreadId = created.id;
      }
    }
  }
  return {
    agentId: conv.agent_id,
    place: {
      spaceId,
      channelId,
      projectId,
      agentId: conv.agent_id,
      threadId: resolvedThreadId,
    },
  };
}

export function createOrchestratorRunHost(): OrchestratorRunHost {
  return {
    async startRun({ spaceId, channelId, prompt, threadId, threadTitle, requestedBy }) {
      const { place, agentId } = await resolveChannelPlace(
        spaceId,
        channelId,
        threadId,
        threadTitle,
      );
      const text = requestedBy ? `[Requested by ${requestedBy}]\n${prompt}` : prompt;
      await sendThreadMessage(place, agentId, text);
      return {
        channelId,
        threadId: place.threadId,
        agentId,
        status: "started",
      };
    },

    async runStatus({ spaceId, channelId, threadId }) {
      const { threads } = await threadAPI.list(spaceId, channelId);
      const thread = threads.find((t) => t.id === threadId);
      if (!thread) {
        return { channelId, threadId, status: "not_found" };
      }
      return {
        channelId,
        threadId,
        status: thread.lease_user_id ? "running" : thread.queued > 0 ? "queued" : "idle",
        leaseUserId: thread.lease_user_id,
        queued: thread.queued,
        lastSeq: thread.last_seq,
        updatedAt: thread.updated_at,
      };
    },

    async runRead({ spaceId, channelId, threadId, limit = 20 }) {
      const { messages } = await threadAPI.messages(
        spaceId,
        channelId,
        threadId,
        undefined,
        Math.min(Math.max(limit, 1), 100),
      );
      const decoded = messages.map((row) => {
        const base = {
          id: row.id,
          seq: row.seq,
          kind: row.kind,
          senderUserId: row.sender_user_id,
          createdAt: row.created_at,
        };
        if (row.kind === "person") {
          const body = decodeBody<PersonBody>(row.body);
          return { ...base, text: body?.text ?? "[unreadable]", done: true };
        }
        if (row.kind === "agent") {
          const body = decodeBody<TurnBody>(row.body);
          if (body)
            return {
              ...base,
              runnerUserId: row.runner_user_id,
              text: body.message.content ?? "",
              done: body.done,
            };
          return { ...base, text: "[unreadable]", done: true };
        }
        return { ...base, text: "", done: true };
      });
      return { channelId, threadId, messages: decoded };
    },
  };
}
