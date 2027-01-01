import type { SpaceRequest } from "@misty/core/request";
import type {
  CreateSpaceRequest,
  CreateSpaceResult,
  Space,
  SpaceInvitationPreview,
  SpacePerson,
} from "./spaceTypes";

/** What is done to a whole Space, and how someone gets into one. */
export const createSpaceLifecycleAPI = (request: SpaceRequest) => ({
  /** The same key asks for the same Space again, so a lost answer never makes two. */
  createSpace: (input: CreateSpaceRequest, key: string) =>
    request<CreateSpaceResult>("/spaces", {
      method: "POST",
      headers: { "Idempotency-Key": key },
      body: JSON.stringify(input),
    }),
  people: () => request<{ people: SpacePerson[] }>("/me/space-people"),
  invitationPreview: (token: string) =>
    request<SpaceInvitationPreview>(`/space-invitations/${encodeURIComponent(token)}`),
  redeemInvitation: (token: string) =>
    request<Space>(`/space-invitations/${encodeURIComponent(token)}`, {
      method: "POST",
      body: JSON.stringify({ accept: true }),
    }),
  rename: (spaceId: string, name: string) =>
    request<Space>(`/spaces/${encodeURIComponent(spaceId)}`, {
      method: "PATCH",
      body: JSON.stringify({ name }),
    }),
  renameGeneralChannel: (spaceId: string, name: string) =>
    request<Space>(`/spaces/${encodeURIComponent(spaceId)}`, {
      method: "PATCH",
      body: JSON.stringify({ general_channel_name: name }),
    }),
  setGeneralChannelTopic: (spaceId: string, topic: string) =>
    request<Space>(`/spaces/${encodeURIComponent(spaceId)}`, {
      method: "PATCH",
      body: JSON.stringify({ general_channel_topic: topic }),
    }),
  setTrashRetention: (spaceId: string, days: number) =>
    request<Space>(`/spaces/${encodeURIComponent(spaceId)}`, {
      method: "PATCH",
      body: JSON.stringify({ trash_retention_days: days }),
    }),
  delete: (spaceId: string, confirmation: string) =>
    request(`/spaces/${encodeURIComponent(spaceId)}`, {
      method: "DELETE",
      body: JSON.stringify({ confirmation }),
    }),
});

/** Someone who took an invitation still has to be let in. */
export const isJoinPending = (value: unknown) =>
  Boolean(value) &&
  typeof value === "object" &&
  (value as { code?: unknown }).code === "join_pending";
