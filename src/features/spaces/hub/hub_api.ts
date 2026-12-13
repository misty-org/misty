import { spaceRequest } from "@/features/spaces/api/api";

export type HubShape = "cloud" | "squircle" | "circle" | "cone" | "blob";
export type HubEyeStyle = "sparkle" | "happy" | "sleepy" | "curious" | "wink" | "glasses";
export type HubMouthStyle = "smile" | "grin" | "cat" | "calm" | "surprised";
export type HubColorTheme = "blue" | "violet" | "green" | "amber" | "pink";
export type HubAccessory =
  | "headphones"
  | "beret"
  | "cap"
  | "bow"
  | "sprout"
  | "crown"
  | "halo"
  | "none";

export interface HubAppearance {
  shape?: HubShape;
  eyes: HubEyeStyle;
  mouth: HubMouthStyle;
  color: HubColorTheme;
  accessory: HubAccessory;
}

export const defaultHubAppearance: HubAppearance = {
  shape: "cloud",
  eyes: "sparkle",
  mouth: "calm",
  color: "blue",
  accessory: "headphones",
};

export function normalizeHubAppearance(raw?: Partial<HubAppearance> | null): HubAppearance {
  return {
    shape: raw?.shape ?? defaultHubAppearance.shape,
    eyes: raw?.eyes ?? defaultHubAppearance.eyes,
    mouth: raw?.mouth ?? defaultHubAppearance.mouth,
    color: raw?.color ?? defaultHubAppearance.color,
    accessory: raw?.accessory ?? defaultHubAppearance.accessory,
  };
}

export interface SpaceHub {
  space_id: string;
  conversation_id: string;
  agent_id: string;
  name: string;
  instructions: string;
  context_text: string;
  voice_id?: string;
  voice_key_saved?: boolean;
  voice_turns_per_day?: number;
  appearance?: HubAppearance;
  skills?: string[];
  enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface SpaceHubPatch {
  name?: string;
  instructions?: string;
  context_text?: string;
  voice_id?: string;
  appearance?: HubAppearance;
  skills?: string[];
  enabled?: boolean;
  conversation_id?: string;
  agent_id?: string;
  voice_turns_per_day?: number;
}

export interface SpaceHubMemory {
  id: string;
  space_id: string;
  title: string;
  content: string;
  category: string;
  created_by_user_id: string;
  created_by_name: string;
  created_at: string;
}

export interface HubTaskReport {
  taskId: string;
  channelId: string;
  threadId: string;
  outcome: "done" | "failed" | "stopped" | "limited";
  requestedBy: string;
  requestedByUserId?: string;
}

export interface HubStartedTask {
  taskId: string;
  channelId: string;
  channelName?: string;
  threadId: string;
  threadTitle?: string;
  device?: { id: string; name: string; owner: string } | null;
  status: "started" | "queued" | "waiting";
  requestedBy: string;
  requestedByUserId?: string;
}

export interface HubMessageMeta {
  report?: HubTaskReport;
  tasks?: HubStartedTask[];
}

export interface SpaceHubMessage {
  id: string;
  space_id: string;
  role: "user" | "assistant";
  sender_user_id?: string | null;
  sender_name?: string;
  run_by_user_id?: string | null;
  run_by_name?: string;
  content: string;
  meta?: HubMessageMeta;
  created_at: string;
}

export function spaceHubPath(spaceId: string): string {
  return `/spaces/${encodeURIComponent(spaceId)}/hub`;
}

export const hubAPI = {
  get: (spaceId: string) => spaceRequest<SpaceHub>(`/spaces/${encodeURIComponent(spaceId)}/core`),
  update: (spaceId: string, patch: SpaceHubPatch) =>
    spaceRequest<SpaceHub>(`/spaces/${encodeURIComponent(spaceId)}/core`, {
      method: "PATCH",
      body: JSON.stringify(patch),
    }),
  setArchived: (spaceId: string, conversationId: string, archived: boolean) =>
    spaceRequest(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}`,
      {
        method: "PATCH",
        body: JSON.stringify({ archived }),
      },
    ),
  listMemories: (spaceId: string) =>
    spaceRequest<{ memories: SpaceHubMemory[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/core/memories`,
    ),
  createMemory: (spaceId: string, input: { title: string; content: string; category?: string }) =>
    spaceRequest<SpaceHubMemory>(`/spaces/${encodeURIComponent(spaceId)}/core/memories`, {
      method: "POST",
      body: JSON.stringify(input),
    }),
  deleteMemory: (spaceId: string, memoryId: string) =>
    spaceRequest<void>(
      `/spaces/${encodeURIComponent(spaceId)}/core/memories/${encodeURIComponent(memoryId)}`,
      {
        method: "DELETE",
      },
    ),
  listMessages: (spaceId: string) =>
    spaceRequest<{ messages: SpaceHubMessage[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/core/messages`,
    ),
  postReply: (spaceId: string, content: string, meta?: HubMessageMeta) =>
    spaceRequest<{ reply: SpaceHubMessage }>(
      `/spaces/${encodeURIComponent(spaceId)}/core/replies`,
      {
        method: "POST",
        body: JSON.stringify({ content, ...(meta ? { meta } : {}) }),
      },
    ),
};
