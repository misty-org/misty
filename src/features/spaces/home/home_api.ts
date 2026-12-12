import { spaceRequest } from "@/features/spaces/api/api";

export type CoreShape = "cloud" | "squircle" | "circle" | "cone" | "blob";
export type CoreEyeStyle = "sparkle" | "happy" | "sleepy" | "curious" | "wink" | "glasses";
export type CoreMouthStyle = "smile" | "grin" | "cat" | "calm" | "surprised";
export type CoreColorTheme = "blue" | "violet" | "green" | "amber" | "pink";
export type CoreAccessory =
  "headphones" | "beret" | "cap" | "bow" | "sprout" | "crown" | "halo" | "none";

export interface CoreAppearance {
  shape?: CoreShape;
  eyes: CoreEyeStyle;
  mouth: CoreMouthStyle;
  color: CoreColorTheme;
  accessory: CoreAccessory;
}

export const defaultCoreAppearance: CoreAppearance = {
  shape: "cloud",
  eyes: "sparkle",
  mouth: "calm",
  color: "blue",
  accessory: "headphones",
};

export function normalizeCoreAppearance(raw?: Partial<CoreAppearance> | null): CoreAppearance {
  return {
    shape: raw?.shape ?? defaultCoreAppearance.shape,
    eyes: raw?.eyes ?? defaultCoreAppearance.eyes,
    mouth: raw?.mouth ?? defaultCoreAppearance.mouth,
    color: raw?.color ?? defaultCoreAppearance.color,
    accessory: raw?.accessory ?? defaultCoreAppearance.accessory,
  };
}

export interface SpaceOrchestrator {
  space_id: string;
  conversation_id: string;
  agent_id: string;
  name: string;
  instructions: string;
  context_text: string;
  appearance?: CoreAppearance;
  skills?: string[];
  enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface SpaceOrchestratorPatch {
  name?: string;
  instructions?: string;
  context_text?: string;
  appearance?: CoreAppearance;
  skills?: string[];
  enabled?: boolean;
}

export interface SpaceCoreMemory {
  id: string;
  space_id: string;
  title: string;
  content: string;
  category: string;
  created_by_user_id: string;
  created_by_name: string;
  created_at: string;
}

export interface SpaceCoreMessage {
  id: string;
  space_id: string;
  role: "user" | "assistant";
  sender_user_id?: string | null;
  sender_name?: string;
  content: string;
  created_at: string;
}

export interface CoreActionResult {
  kind: "memory" | "channel";
  label: string;
  channel_id?: string;
  memory_id?: string;
}

export function spaceOrchestratorPath(spaceId: string): string {
  return `/spaces/${encodeURIComponent(spaceId)}/core`;
}

export const spaceCorePath = spaceOrchestratorPath;

export const spaceHomePath = spaceOrchestratorPath;

export const orchestratorAPI = {
  get: (spaceId: string) =>
    spaceRequest<SpaceOrchestrator>(`/spaces/${encodeURIComponent(spaceId)}/core`),
  update: (spaceId: string, patch: SpaceOrchestratorPatch) =>
    spaceRequest<SpaceOrchestrator>(`/spaces/${encodeURIComponent(spaceId)}/core`, {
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
    spaceRequest<{ memories: SpaceCoreMemory[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/core/memories`,
    ),
  createMemory: (spaceId: string, input: { title: string; content: string; category?: string }) =>
    spaceRequest<SpaceCoreMemory>(`/spaces/${encodeURIComponent(spaceId)}/core/memories`, {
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
    spaceRequest<{ messages: SpaceCoreMessage[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/core/messages`,
    ),
  sendMessage: (spaceId: string, content: string) =>
    spaceRequest<{
      message: SpaceCoreMessage;
      reply?: SpaceCoreMessage;
      actions?: CoreActionResult[];
    }>(`/spaces/${encodeURIComponent(spaceId)}/core/messages`, {
      method: "POST",
      body: JSON.stringify({ content }),
    }),
  postReply: (spaceId: string, content: string) =>
    spaceRequest<{ reply: SpaceCoreMessage }>(
      `/spaces/${encodeURIComponent(spaceId)}/core/replies`,
      {
        method: "POST",
        body: JSON.stringify({ content }),
      },
    ),
};
