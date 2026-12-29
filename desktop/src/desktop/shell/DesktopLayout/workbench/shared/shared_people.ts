import { useEffect, useMemo } from "react";
import { loadSpaceMembers, useSpacesStore } from "@/features/spaces";

/** The people of a Space by id. Someone who left has no name here anymore. */
export function useSpacePeople(spaceId: string) {
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  useEffect(() => {
    if (!members) void loadSpaceMembers(spaceId).catch(() => undefined);
  }, [members, spaceId]);
  return useMemo(() => {
    const byId = new Map((members ?? []).map((member) => [member.user_id, member]));
    return {
      nameOf: (userId: string) => byId.get(userId)?.name || "Someone",
      avatarOf: (userId: string) => byId.get(userId)?.avatar_version ?? 0,
    };
  }, [members]);
}

export type SpacePeople = ReturnType<typeof useSpacePeople>;

/** Who is in it, those who are here now first. */
export const byPresence = <T extends { user_id: string }>(
  members: readonly T[],
  online: readonly string[],
) =>
  [...members].sort(
    (a, b) => Number(online.includes(b.user_id)) - Number(online.includes(a.user_id)),
  );

export const peopleCount = (count: number) => (count === 1 ? "1 person" : `${count} people`);
