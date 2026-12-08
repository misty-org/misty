import { useMemo } from "react";
import type { AvatarDecoration } from "@/shared/lib/avatar_decoration";
import { spaceRequest } from "@/features/spaces/api/api";
import { refreshSpaceResource, useSpaceResource } from "@/features/spaces/api/space_resource";

export interface BlockedPerson {
  user_id: string;
  username: string;
  avatar_version: number;
  avatar_decoration?: AvatarDecoration;
}

const blockedPath = "/blocks";
const id = (value: string) => encodeURIComponent(value);

export const blocksAPI = {
  blocked: () =>
    spaceRequest<{ blocked: BlockedPerson[] | null }>(blockedPath).then(
      (result) => result.blocked ?? [],
    ),
  block: (userId: string) => spaceRequest(`/blocks/${id(userId)}`, { method: "PUT" }),
  unblock: (userId: string) => spaceRequest(`/blocks/${id(userId)}`, { method: "DELETE" }),
};

export function useBlocked() {
  return useSpaceResource<BlockedPerson[]>(blockedPath, blocksAPI.blocked);
}

const noneBlocked: ReadonlySet<string> = new Set();

export function useBlockedIds(): ReadonlySet<string> {
  const blocked = useBlocked().data;
  return useMemo(
    () => (blocked?.length ? new Set(blocked.map((person) => person.user_id)) : noneBlocked),
    [blocked],
  );
}

export function withoutBlocked<T extends { sender_user_id?: string }>(
  messages: T[],
  blocked: ReadonlySet<string>,
): T[] {
  if (!blocked.size) return messages;
  return messages.filter(
    (message) => !message.sender_user_id || !blocked.has(message.sender_user_id),
  );
}

export function reloadBlocked() {
  return refreshSpaceResource(blockedPath, blocksAPI.blocked);
}

export async function blockPerson(userId: string): Promise<void> {
  await blocksAPI.block(userId);
  await reloadBlocked().catch(() => undefined);
}

export async function unblockPerson(userId: string): Promise<void> {
  await blocksAPI.unblock(userId);
  await reloadBlocked().catch(() => undefined);
}
