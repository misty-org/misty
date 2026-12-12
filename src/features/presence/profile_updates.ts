import { useEffect } from "react";
import { useUserStore } from "@/features/account";
import { onRealtimeMessage, useSpacesStore } from "@/features/spaces";
import { readAvatarDecoration, type AvatarDecoration } from "@/shared/lib/avatar_decoration";

type ProfilePatch = { avatar_version?: number; avatar_decoration?: AvatarDecoration };

function profilePatch(source: Record<string, unknown> | undefined): ProfilePatch | null {
  if (!source) return null;
  const patch: ProfilePatch = {};
  if (typeof source.avatar_version === "number") patch.avatar_version = source.avatar_version;
  if ("avatar_decoration" in source)
    patch.avatar_decoration = readAvatarDecoration(source.avatar_decoration);
  return Object.keys(patch).length ? patch : null;
}

function withProfile<T extends { user_id: string }>(
  people: T[],
  userId: string,
  patch: ProfilePatch,
): T[] {
  if (!people.some((person) => person.user_id === userId)) return people;
  return people.map((person) => (person.user_id === userId ? { ...person, ...patch } : person));
}

function applyPersonProfile(userId: string, patch: ProfilePatch) {
  useSpacesStore.setState((state) => {
    let changed = false;
    const membersBySpace = Object.fromEntries(
      Object.entries(state.membersBySpace).map(([spaceId, members]) => {
        const next = withProfile(members, userId, patch);
        if (next !== members) changed = true;
        return [spaceId, next];
      }),
    );
    return changed ? { membersBySpace } : state;
  });
  if (useUserStore.getState().me?.id === userId) useUserStore.getState().patchMe(patch);
}

export function useProfileUpdates(accountId: string | undefined) {
  useEffect(() => {
    if (!accountId) return;
    const stopProfile = onRealtimeMessage("profile", (message) => {
      const profile = message.profile as Record<string, unknown> | undefined;
      const userId = profile?.user_id;
      const patch = profilePatch(profile);
      if (typeof userId === "string" && userId && patch) applyPersonProfile(userId, patch);
    });
    const onPerson = (event: Event) => {
      const detail = (event as CustomEvent<{ userId?: string; avatar_decoration?: unknown }>)
        .detail;
      if (!detail?.userId) return;
      applyPersonProfile(detail.userId, {
        avatar_decoration: readAvatarDecoration(detail.avatar_decoration),
      });
    };
    window.addEventListener("misty:avatar-decoration", onPerson);
    return () => {
      stopProfile();
      window.removeEventListener("misty:avatar-decoration", onPerson);
    };
  }, [accountId]);
}
