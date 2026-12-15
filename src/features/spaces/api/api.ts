import {
  APIRequestError,
  HttpRequestError,
  apiRequest,
  assertStableAPISession,
  resolveRequiredAPIBase,
} from "@/api/client";
import { cachedRequest } from "@/api/cache/cached_request";
import { accountLimitMessages } from "@/api/client/account_limits";
import { isSpaceReferenceOnly, isSpaceWriteRequest, setSpaceReferenceOnly } from "./connectivity";
import { createSpaceConversationsAPI } from "./conversations";
import { createSpacePinsAPI } from "./pins";
import type {
  CreateSpaceRequest,
  CreateSpaceResult,
  Space,
  SpaceInvitationPreview,
  SpaceNode,
  SpacePerson,
  SpacesSnapshot,
} from "./dto/entities";
import { createSpaceMembersAPI } from "./members";
import { createSpaceRolesAPI } from "./roles";
import { createSpaceChatAPI } from "./chat";
import { spaceAttachmentsAPI } from "./attachments";
import { fetchProtectedBlob } from "./protected_download";
import type { SpaceRequestInit } from "./space_request_types";
import { readAvatarDecoration, type AvatarDecoration } from "@/shared/lib/avatar_decoration";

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
  return spaceRequest<CreateSpaceResult>("/spaces", {
    method: "POST",
    headers: { "Idempotency-Key": idempotencyKey },
    body: JSON.stringify(request),
  }).then((result) => {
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
    model_key_needed: "Pick a default engine in Settings › Agents.",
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
      "The engine's model is unavailable. Pick another default engine in Settings › Agents.",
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
    invalid_request: "Misty could not validate that request.",
    internal_error: "Misty could not load this Space right now. Try again in a moment.",
  };
  return code && messages[code] ? messages[code] : fallback.trim() || "The Space request failed.";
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
  people: () => spaceRequest<{ people: SpacePerson[] }>("/me/space-people"),
  invitationPreview: (token: string) =>
    spaceRequest<SpaceInvitationPreview>(`/space-invitations/${encodeURIComponent(token)}`),
  redeemInvitation: (token: string) =>
    spaceRequest<Space>(`/space-invitations/${encodeURIComponent(token)}`, {
      method: "POST",
      body: JSON.stringify({ accept: true }),
    }),
  rename: (spaceId: string, name: string) =>
    spaceRequest<Space>(`/spaces/${encodeURIComponent(spaceId)}`, {
      method: "PATCH",
      body: JSON.stringify({ name }),
    }),
  renameGeneralChannel: (spaceId: string, name: string) =>
    spaceRequest<Space>(`/spaces/${encodeURIComponent(spaceId)}`, {
      method: "PATCH",
      body: JSON.stringify({ general_channel_name: name }),
    }),
  delete: (spaceId: string, confirmation: string) =>
    spaceRequest(`/spaces/${encodeURIComponent(spaceId)}`, {
      method: "DELETE",
      body: JSON.stringify({ confirmation }),
    }),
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
    const { useSpacesStore } = await import("@/features/spaces/list/use_spaces_store");
    useSpacesStore.setState((state) => ({
      spaces: state.spaces.map((space) =>
        space.id === spaceId ? { ...space, avatar_decoration } : space,
      ),
    }));
    return avatar_decoration;
  },
  ...createSpaceMembersAPI(spaceRequest, fetchProtectedBlob),
  ...createSpaceRolesAPI(spaceRequest),
  ...createSpaceConversationsAPI(spaceRequest),
  ...createSpacePinsAPI(spaceRequest),
  ...createSpaceChatAPI(spaceRequest),
  nodes: (spaceId: string, onCached?: (value: { nodes: SpaceNode[] }) => void) =>
    spaceRequest<{ nodes: SpaceNode[] }>(`/spaces/${encodeURIComponent(spaceId)}/nodes`, {
      onCached,
    }),
  resolve: (spaceId: string, nodeId: string, disposition: "open" | "download") =>
    spaceRequest<{ ticket: string; url: string; expires_in: number }>(
      `/spaces/${encodeURIComponent(spaceId)}/nodes/${encodeURIComponent(nodeId)}/resolve`,
      { method: "POST", body: JSON.stringify({ disposition }) },
    ),
  realtimeTicket: (after: number) =>
    spaceRequest<{ ticket: string; expires_in: number }>("/realtime/tickets", {
      method: "POST",
      body: JSON.stringify({ after }),
      allowWhileReferenceOnly: true,
    }),
  ...spaceAttachmentsAPI,
};
