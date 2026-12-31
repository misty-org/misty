import {
  APIRequestError,
  HttpRequestError,
  apiRequest,
  assertStableAPISession,
  resolveRequiredAPIBase,
} from "@/api/client";
import { cachedRequest } from "@/api/cache/cachedRequest";
import { accountLimitMessages } from "@/api/client/accountLimits";
import { decodeAPIError } from "@/api/client/errors";
import { isSpaceReferenceOnly, isSpaceWriteRequest, setSpaceReferenceOnly } from "./connectivity";
import { createSpaceConversationsAPI } from "@misty/work/spaces/conversationMessagesApi";
import { createSpaceChannelsAPI } from "@misty/work/spaces/channelsApi";
import { createSpaceLifecycleAPI } from "@misty/work/spaces/spacesApi";
import { createSpacePinsAPI } from "@misty/work/spaces/pinsApi";
import type {
  CreateSpaceRequest,
  CreateSpaceResult,
  SpaceConversation,
  SpacesSnapshot,
} from "./dto/entities";
import { createSpaceMembersAPI } from "@misty/work/spaces/membersApi";
import { createSpaceRolesAPI } from "@misty/work/spaces/rolesApi";
import { createSpaceChatAPI } from "@misty/work/spaces/chatApi";
import { createSpaceDueJobsAPI } from "@misty/work/spaces/dueJobsApi";
import { createSpaceModerationAPI } from "@misty/work/spaces/moderationApi";
import { createSpaceOnboardingAPI } from "@misty/work/spaces/onboardingApi";
import { createSpaceExpressionAPI } from "@misty/work/spaces/expressionApi";
import { createSpacePollsAPI } from "@misty/work/spaces/pollsApi";
import { createSpaceCommunityAPI } from "@misty/work/spaces/communityApi";
import { spaceAttachmentsAPI } from "./attachments";
import { fetchProtectedBlob } from "./protectedDownload";
import type { SpaceRequestInit } from "./spaceRequestTypes";
import { readAvatarDecoration, type AvatarDecoration } from "@/shared/lib/avatarDecoration";

export class SpaceRequestError extends APIRequestError {
  constructor(message: string, status: number, code?: string, responseText = "") {
    super(message, status, code, responseText);
    this.name = "SpaceRequestError";
  }
}

export async function resolveSpacesAPIBase(): Promise<string> {
  return resolveRequiredAPIBase();
}

export async function spaceRequest<T = void>(path: string, init?: SpaceRequestInit): Promise<T> {
  if (
    isSpaceReferenceOnly() &&
    isSpaceWriteRequest(init?.method) &&
    !init?.allowWhileReferenceOnly
  ) {
    throw new SpaceRequestError(
      "Spaces are unavailable while Misty reconnects.",
      503,
      "offline_reference_only",
    );
  }
  const {
    allowWhileReferenceOnly: _allowWhileReferenceOnly,
    onCached,
    ...requestInit
  } = init ?? {};
  try {
    return await (onCached
      ? cachedRequest<T>(path, { onCached: onCached as (value: T) => void, init: requestInit })
      : apiRequest<T>(path, requestInit));
  } catch (error) {
    if (error instanceof APIRequestError) {
      throw new SpaceRequestError(
        spaceErrorMessage(error.code, error.responseText || error.message),
        error.status,
        error.code,
        error.responseText,
      );
    }
    if (error instanceof HttpRequestError) setSpaceReferenceOnly(true);
    throw error;
  }
}

const pendingSpaceCreationKeys = new Map<string, string>();

function createSpaceRequest(request: CreateSpaceRequest): Promise<CreateSpaceResult> {
  const fingerprint = JSON.stringify(request);
  const idempotencyKey = pendingSpaceCreationKeys.get(fingerprint) ?? crypto.randomUUID();
  pendingSpaceCreationKeys.set(fingerprint, idempotencyKey);
  return createSpaceLifecycleAPI(spaceRequest)
    .createSpace(request, idempotencyKey)
    .then((result) => {
      pendingSpaceCreationKeys.delete(fingerprint);
      return result;
    });
}

export function assertStableSpaceAccount(generation: number): void {
  try {
    assertStableAPISession(generation);
  } catch (error) {
    if (error instanceof APIRequestError) {
      throw new SpaceRequestError(error.message, error.status, error.code, error.responseText);
    }
    throw error;
  }
}

export function spaceErrorMessage(code: string | undefined, fallback: string): string {
  const reason = quotaReason(fallback) ?? code;
  const quotaMessages: Record<string, string> = {
    personal_storage_limit_reached:
      "Your personal storage is full. Free some of your contributions to add more. Existing files remain available.",
    space_storage_limit_reached:
      "Your cloud storage is full. Free some storage to add more. Existing files remain available.",
  };
  if (reason && quotaMessages[reason]) return quotaMessages[reason];
  const messages: Record<string, string> = {
    not_authenticated:
      "Your Misty session is unavailable. Sign out, then sign in again before creating a Space.",
    forbidden: "You no longer have access to this Space.",
    not_found: "That Space item no longer exists.",
    space_limit_reached: "This account has reached its Space limit.",
    spaces_limit_reached: accountLimitMessages.spaces_limit_reached!,
    space_people_limit_reached: accountLimitMessages.space_people_limit_reached!,
    space_agent_limit_reached: accountLimitMessages.space_agent_limit_reached!,
    space_upload_limit_reached: accountLimitMessages.space_upload_limit_reached!,
    space_ownership_limit_reached:
      "You have reached this server’s owned Space limit. Delete an owned Space permanently before creating another.",
    owner_storage_quota_exceeded: accountLimitMessages.owner_storage_quota_exceeded!,
    space_storage_quota_exceeded: accountLimitMessages.space_storage_quota_exceeded!,
    storage_limit_reached: accountLimitMessages.storage_limit_reached!,
    account_suspended: accountLimitMessages.account_suspended!,
    account_closing: accountLimitMessages.account_closing!,
    model_key_needed: "Pick a default engine in Hub › Agents.",
    library_uploads_disabled: "Uploads to Files are temporarily unavailable.",
    upload_verification_failed: "Misty could not verify the uploaded file.",
    dangerous_file_type: "This file type cannot be stored safely.",
    malware_detected: "This upload was rejected because it matched a malware signature.",
    space_node_limit_reached: "This Space has reached its 5,000-item limit.",
    version_conflict: "Someone else changed this item. Reload it before saving again.",
    project_linked_elsewhere:
      "Some of this project's tasks are linked to tasks in other projects. Remove those links first.",
    project_has_files: "Some of this project's tasks have files on them. Remove the files first.",
    project_key_taken: "That Space already has a project with this key. Change the key first.",
    offline_reference_only: "Spaces are unavailable while Misty reconnects.",
    remote_control_off:
      "Remote control is off on the selected device. Choose another device or run it here.",
    agent_model_unavailable:
      "The engine's model is unavailable. Pick another default engine in Hub › Agents.",
    provider_not_configured:
      "This provider’s sign-in is not available on the current Misty server.",
    invite_expired: "That invitation has expired.",
    user_not_found: "Nobody has that username.",
    library_previews_disabled: "Previews aren't turned on for this server.",
    preview_unavailable: "There's no preview for this file.",
    library_object_mismatch: "The uploaded file didn't match what was sent. Try again.",
    library_preview_mismatch: "The preview didn't match the file. Try again.",
    library_direct_transfer_required: "This file has to be uploaded directly. Try again.",
    folder_direct_transfer_unavailable:
      "This server can't share folders yet: its file storage isn't set up for direct uploads.",
    folder_blobs_missing: "Some files didn't finish uploading. Try again.",
    priority_required: "This team asks for a priority before a task leaves triage.",
    invalid_request: "Misty could not validate that request.",
    internal_error: "Misty could not load this Space right now. Try again in a moment.",
  };
  if (code && messages[code]) return messages[code];
  const said = fallback.trim();
  if (!said) return "The Space request failed.";
  // A bare answer from the server is never shown as it is.
  return said.startsWith("{") ? decodeAPIError(said).message : said;
}

function quotaReason(responseText: string): string | undefined {
  try {
    const value = JSON.parse(responseText) as { reason?: unknown };
    return typeof value.reason === "string" ? value.reason : undefined;
  } catch {
    return undefined;
  }
}

export const spacesAPI = {
  snapshot: (onCached?: (value: SpacesSnapshot) => void) =>
    spaceRequest<SpacesSnapshot>("/spaces", { onCached }),
  create: createSpaceRequest,
  spacePicture: (spaceId: string, version?: number) =>
    fetchProtectedBlob(
      `/spaces/${encodeURIComponent(spaceId)}/avatar${version ? `?v=${version}` : ""}`,
    ),
  setSpacePicture: (spaceId: string, png: Blob) =>
    spaceRequest<{ avatar_version: number }>(`/spaces/${encodeURIComponent(spaceId)}/avatar`, {
      method: "PUT",
      headers: { "Content-Type": "image/png" },
      body: png,
    }),
  removeSpacePicture: (spaceId: string) =>
    spaceRequest<{ avatar_version: number }>(`/spaces/${encodeURIComponent(spaceId)}/avatar`, {
      method: "DELETE",
    }),
  setSpaceAvatarDecoration: async (spaceId: string, decoration: AvatarDecoration) => {
    const result = await spaceRequest<{ avatar_decoration?: AvatarDecoration }>(
      `/spaces/${encodeURIComponent(spaceId)}/avatar/decoration`,
      { method: "PUT", body: JSON.stringify(decoration) },
    );
    const avatar_decoration = readAvatarDecoration(result?.avatar_decoration);
    const { useSpacesStore } = await import("@/features/spaces/list/useSpacesStore");
    useSpacesStore.setState((state) => ({
      spaces: state.spaces.map((space) =>
        space.id === spaceId ? { ...space, avatar_decoration } : space,
      ),
    }));
    return avatar_decoration;
  },
  personAvatar: (userId: string, version?: number) =>
    fetchProtectedBlob(
      `/people/${encodeURIComponent(userId)}/avatar${version ? `?v=${version}` : ""}`,
    ),
  memberAvatar: (spaceId: string, userId: string, version?: number) =>
    fetchProtectedBlob(
      `/spaces/${encodeURIComponent(spaceId)}/members/${encodeURIComponent(userId)}/avatar${version ? `?v=${version}` : ""}`,
    ),
  updateSpaceProfile: (spaceId: string, nickname: string) =>
    spaceRequest<{ nickname: string }>(`/spaces/${encodeURIComponent(spaceId)}/me/profile`, {
      method: "PUT",
      body: JSON.stringify({ nickname }),
    }),
  uploadSpaceMemberAvatar: async (spaceId: string, png: Blob) => {
    const response = await spaceRequest<{ space_avatar_version: number }>(
      `/spaces/${encodeURIComponent(spaceId)}/me/avatar`,
      {
        method: "PUT",
        body: png,
        headers: { "Content-Type": "image/png" },
      },
    );
    return response;
  },
  removeSpaceMemberAvatar: (spaceId: string) =>
    spaceRequest<{ space_avatar_version: number }>(
      `/spaces/${encodeURIComponent(spaceId)}/me/avatar`,
      { method: "DELETE" },
    ),
  removeConversationMember: (spaceId: string, conversationId: string, userId: string) =>
    spaceRequest<{ conversation: SpaceConversation }>(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/members/${encodeURIComponent(userId)}`,
      { method: "DELETE" },
    ),
  conversationAvatar: (spaceId: string, conversationId: string, version?: number) =>
    fetchProtectedBlob(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/avatar${version ? `?v=${version}` : ""}`,
    ),
  uploadConversationAvatar: (spaceId: string, conversationId: string, png: Blob) =>
    spaceRequest<{ avatar_version: number }>(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/avatar`,
      { method: "PUT", body: png, headers: { "Content-Type": "image/png" } },
    ),
  removeConversationAvatar: (spaceId: string, conversationId: string) =>
    spaceRequest<{ avatar_version: number }>(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/avatar`,
      { method: "DELETE" },
    ),
  myDMPrivacy: (spaceId: string) =>
    spaceRequest<{ dm_policy: "everyone" | "shared_role" | "none"; dm_min_member_days: number }>(
      `/spaces/${encodeURIComponent(spaceId)}/me/dm-privacy`,
    ),
  setMyDMPrivacy: (
    spaceId: string,
    input: { dm_policy: "everyone" | "shared_role" | "none"; dm_min_member_days: number },
  ) =>
    spaceRequest<{ dm_policy: "everyone" | "shared_role" | "none"; dm_min_member_days: number }>(
      `/spaces/${encodeURIComponent(spaceId)}/me/dm-privacy`,
      { method: "PUT", body: JSON.stringify(input) },
    ),
  startCallRing: (spaceId: string, conversationId: string, video: boolean) =>
    spaceRequest<{ ring_id: string; recipients: string[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/call/ring`,
      { method: "POST", body: JSON.stringify({ video }) },
    ),
  respondCallRing: (
    spaceId: string,
    conversationId: string,
    ringId: string,
    action: "answer" | "decline" | "cancel",
  ) =>
    spaceRequest<void>(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/call/ring/${encodeURIComponent(ringId)}/respond`,
      { method: "POST", body: JSON.stringify({ action }) },
    ),
  setVoiceChannelUserLimit: (spaceId: string, conversationId: string, userLimit: number) =>
    spaceRequest<SpaceConversation>(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}`,
      { method: "PATCH", body: JSON.stringify({ user_limit: userLimit }) },
    ),
  setVoiceChannelStatus: (spaceId: string, conversationId: string, status: string) =>
    spaceRequest<SpaceConversation>(
      `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/voice-status`,
      { method: "PUT", body: JSON.stringify({ status }) },
    ),
  memberBanner: (spaceId: string, userId: string, version?: number) =>
    fetchProtectedBlob(
      `/spaces/${encodeURIComponent(spaceId)}/members/${encodeURIComponent(userId)}/banner${version ? `?v=${version}` : ""}`,
    ),
  customEmojiImage: (spaceId: string, emojiId: string) =>
    fetchProtectedBlob(
      `/spaces/${encodeURIComponent(spaceId)}/emoji/${encodeURIComponent(emojiId)}/image`,
    ),
  stickerImage: (spaceId: string, stickerId: string) =>
    fetchProtectedBlob(
      `/spaces/${encodeURIComponent(spaceId)}/stickers/${encodeURIComponent(stickerId)}/image`,
    ),
  gifStatus: () => spaceRequest<{ enabled: boolean }>("/gifs/status"),
  searchGifs: (query: string) =>
    spaceRequest<{
      items: Array<{
        id: string;
        title: string;
        preview_url: string;
        url: string;
        width?: number;
        height?: number;
      }>;
    }>(query.trim() ? `/gifs/search?q=${encodeURIComponent(query.trim())}` : "/gifs/trending").then(
      (res) => res.items ?? [],
    ),
  ...createSpaceLifecycleAPI(spaceRequest),
  ...createSpaceMembersAPI(spaceRequest),
  ...createSpaceRolesAPI(spaceRequest),
  ...createSpaceChannelsAPI(spaceRequest),
  ...createSpaceConversationsAPI(spaceRequest),
  ...createSpacePinsAPI(spaceRequest),
  ...createSpaceChatAPI(spaceRequest),
  ...createSpaceDueJobsAPI(spaceRequest),
  ...createSpaceModerationAPI(spaceRequest),
  ...createSpaceOnboardingAPI(spaceRequest),
  ...createSpaceExpressionAPI(spaceRequest),
  ...createSpacePollsAPI(spaceRequest),
  ...createSpaceCommunityAPI(spaceRequest),
  realtimeTicket: (after: number) =>
    spaceRequest<{ ticket: string; expires_in: number }>("/realtime/tickets", {
      method: "POST",
      body: JSON.stringify({ after }),
      allowWhileReferenceOnly: true,
    }),
  ...spaceAttachmentsAPI,
};
