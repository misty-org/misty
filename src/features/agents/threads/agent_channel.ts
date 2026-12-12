import {
  spaceIds,
  spacesGateway,
  type SpaceChannelInfo,
} from "@/features/agents/spaces-gateway/spaces_gateway";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { useUserStore } from "@/features/account/core";
import { threadAPI } from "@/features/agents/channel-threads/thread_api";
import { createThread } from "@/features/agents/channel-threads/thread_actions";
import { sendThreadMessage } from "@/features/agents/channel-threads/thread_runner";
import {
  findThreadPlace,
  threadPlaceOf,
  useThreadStore,
  type ChannelPlace,
} from "@/features/agents/channel-threads/thread_store";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";

const canSend = (channel: SpaceChannelInfo) =>
  !channel.permissions ||
  channel.permissions.includes("messages.write") ||
  channel.permissions.includes("administrator");

function agentOf(agentId: string) {
  return usePersonalAgentsStore.getState().agents.find((agent) => agent.id === agentId);
}

function spacesFor(agentId: string, spaceId?: string) {
  const home = agentOf(agentId)?.space_id;
  const all = spaceIds();
  return [...new Set([spaceId, home, ...all].filter((id): id is string => Boolean(id)))];
}

export function knownAgentChannel(agentId: string): ChannelPlace | undefined {
  return Object.values(useThreadStore.getState().channels).find(
    (channel) => channel.place.agentId === agentId,
  )?.place;
}

export async function agentChannels(agentId: string, spaceId?: string): Promise<ChannelPlace[]> {
  for (const id of spacesFor(agentId, spaceId)) {
    const listed = await spacesGateway
      .get()
      .conversations(id)
      .catch(() => null);
    const found = (listed?.conversations ?? [])
      .filter(
        (channel) =>
          channel.kind === "agent" &&
          channel.agent_id === agentId &&
          channel.readable !== false &&
          channel.project_id,
      )
      .sort((a, b) => a.created_at.localeCompare(b.created_at))
      .map((channel) => ({
        spaceId: id,
        channelId: channel.id,
        projectId: channel.project_id!,
        agentId,
      }));
    if (found.length) return found;
  }
  return [];
}

async function writableChannel(agentId: string, spaceId?: string): Promise<ChannelPlace> {
  for (const id of spacesFor(agentId, spaceId)) {
    const listed = await spacesGateway
      .get()
      .conversations(id)
      .catch(() => null);
    if (!listed) continue;
    const found = listed.conversations
      .filter(
        (channel) =>
          channel.kind === "agent" &&
          channel.agent_id === agentId &&
          channel.readable !== false &&
          channel.project_id &&
          canSend(channel),
      )
      .sort((a, b) => a.created_at.localeCompare(b.created_at))[0];
    if (found) return { spaceId: id, channelId: found.id, projectId: found.project_id!, agentId };
  }
  const agent = agentOf(agentId);
  const home = agent?.space_id;
  if (!agent || !home || !agent.project_id)
    throw new Error("This agent has no agent channel you can send to.");
  const listed = await spacesGateway.get().conversations(home);
  const category = [...(listed.categories ?? [])].sort((a, b) => a.position - b.position)[0];
  const made = await spacesGateway
    .get()
    .createConversation(home, agent.name.slice(0, 80) || "Agent", {
      kind: "agent",
      agentId,
      categoryId: category?.id ?? null,
    });
  return {
    spaceId: home,
    channelId: made.id,
    projectId: made.project_id || agent.project_id,
    agentId,
  };
}

export async function startAgentThread(input: {
  agentId: string;
  title: string;
  prompt: string;
  open: boolean;
  spaceId?: string;
}): Promise<ThreadPlace> {
  const channel = await writableChannel(input.agentId, input.spaceId);
  const me = useUserStore.getState().me?.id;
  const thread = await createThread(channel, {
    title: input.title.trim().slice(0, 120),
    open: input.open,
    members: input.open || !me ? [] : [me],
  });
  const place = threadPlaceOf(thread, channel);
  await sendThreadMessage(place, input.agentId, input.prompt);
  return place;
}

export async function findAgentThread(
  agentId: string,
  threadId: string,
): Promise<ThreadPlace | undefined> {
  const known = findThreadPlace(threadId);
  if (known) return known;
  for (const channel of await agentChannels(agentId)) {
    const listed = await threadAPI.list(channel.spaceId, channel.channelId).catch(() => null);
    if (listed?.threads.some((thread) => thread.id === threadId)) return { ...channel, threadId };
  }
  return undefined;
}

export function askAgentInThread(agentId: string, prompt: string, spaceId?: string) {
  return startAgentThread({
    agentId,
    title: prompt.trim().replace(/\s+/g, " ").slice(0, 80),
    prompt,
    open: false,
    spaceId,
  });
}
