import { useEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { useUserStore } from "@/features/account";
import { APIRequestError } from "@/api/client/errors";
import { openSettings } from "@/features/settings";
import { spaceRequest } from "@/features/spaces/api/api";

export interface SpaceSecurity {
  approve_joins: boolean;
  require_second_factor: boolean;
}

const securityPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/security`;

export const spaceSecurityAPI = {
  get: (spaceId: string) => spaceRequest<SpaceSecurity>(securityPath(spaceId)),
  set: (spaceId: string, settings: SpaceSecurity) =>
    spaceRequest<SpaceSecurity>(securityPath(spaceId), {
      method: "PUT",
      body: JSON.stringify(settings),
    }),
};

export interface SpaceJoinRequest {
  user_id: string;
  name: string;
  avatar_version: number;
  invited_by_user_id: string;
  invited_by_name: string;
  created_at: string;
}

const joinRequestsPath = (spaceId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/join-requests`;

export const spaceJoinRequestsAPI = {
  list: (spaceId: string) =>
    spaceRequest<{ requests?: SpaceJoinRequest[] } | undefined>(joinRequestsPath(spaceId)).then(
      (result) => (Array.isArray(result?.requests) ? result.requests : []),
    ),
  decide: (spaceId: string, userId: string, approve: boolean) =>
    spaceRequest(`${joinRequestsPath(spaceId)}/${encodeURIComponent(userId)}`, {
      method: "POST",
      body: JSON.stringify({ approve }),
    }),
};

export const isSecondFactorNeeded = (error: unknown) =>
  error instanceof APIRequestError && error.code === "second_factor_needed";

export const isJoinPending = (value: unknown) =>
  Boolean(value) &&
  typeof value === "object" &&
  (value as { code?: unknown }).code === "join_pending";

export async function blockedBySecondFactor(spaceId: string): Promise<boolean> {
  try {
    await spaceSecurityAPI.get(spaceId);
    return false;
  } catch (error) {
    return error instanceof APIRequestError && error.status === 403;
  }
}

export const turnOnSecondFactor = { label: "Turn on", onSelect: () => openSettings("two-factor") };

export function notifySecondFactorNeeded(spaceName: string) {
  notify({
    id: `second-factor:${spaceName}`,
    message: `${spaceName} asks everyone to use two-factor authentication. Turn it on to open it.`,
    action: turnOnSecondFactor,
  });
}

export function notifyJoinPending(spaceName: string) {
  notify({ message: `Your request to join ${spaceName} waits for an admin's approval.` });
}

export function useBlockedBySecondFactor(spaceId: string, failed: boolean, retry: () => void) {
  const hasSecondFactor = useUserStore((state) => Boolean(state.me?.second_factor));
  const [blocked, setBlocked] = useState<string | null>(null);
  const retried = useRef(retry);
  useEffect(() => {
    retried.current = retry;
  }, [retry]);
  useEffect(() => {
    if (!failed || hasSecondFactor || !spaceId) return;
    let active = true;
    void blockedBySecondFactor(spaceId).then((answer) => {
      if (active && answer) setBlocked(spaceId);
    });
    return () => {
      active = false;
    };
  }, [spaceId, failed, hasSecondFactor]);
  useEffect(() => {
    if (!hasSecondFactor || blocked === null) return;
    setBlocked(null);
    retried.current();
  }, [hasSecondFactor, blocked]);
  return blocked === spaceId && !hasSecondFactor;
}
