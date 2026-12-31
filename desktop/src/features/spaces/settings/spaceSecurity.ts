import { isJoinPending } from "@misty/work/spaces/spacesApi";
import { createJoinRequestsAPI, createSpaceSecurityAPI } from "@misty/work/spaces/securityApi";
import { useEffect, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { useUserStore } from "@/features/account";
import { APIRequestError } from "@/api/client/errors";
import { openSettings } from "@/features/settings";
import { spaceRequest } from "@/features/spaces/api/api";

export type { SpaceJoinRequest, SpaceSecurity } from "@misty/work/spaces/securityApi";

export const spaceSecurityAPI = createSpaceSecurityAPI(spaceRequest);
export const spaceJoinRequestsAPI = createJoinRequestsAPI(spaceRequest);

export const isSecondFactorNeeded = (error: unknown) =>
  error instanceof APIRequestError && error.code === "second_factor_needed";

export { isJoinPending };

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
