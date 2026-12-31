import { personPortrait } from "@/shared/lib/personPortrait";
import { pictureFor, useVersionedPicture } from "@/shared/lib/versionedPicture";
import { spacesAPI } from "@/features/spaces/api/api";

export function memberPicture(
  userId: string,
  version: number,
  spaceId?: string,
  spaceAvatarVersion?: number,
) {
  if (spaceId && spaceAvatarVersion && spaceAvatarVersion > 0) {
    return pictureFor(`space-person:${spaceId}:${userId}`, spaceAvatarVersion, (asked) =>
      spacesAPI.memberAvatar(spaceId, userId, asked),
    );
  }
  return pictureFor(`person:${userId}`, version, (asked) => spacesAPI.personAvatar(userId, asked));
}

export function useMemberPicture(
  userId: string,
  version = 0,
  slot?: number | null,
  spaceId?: string,
  spaceAvatarVersion = 0,
) {
  const useSpace = Boolean(spaceId && spaceAvatarVersion > 0);
  const picture = useVersionedPicture(
    useSpace ? `space-person:${spaceId}:${userId}` : `person:${userId}`,
    useSpace ? spaceAvatarVersion : version,
    (asked) =>
      useSpace && spaceId
        ? spacesAPI.memberAvatar(spaceId, userId, asked)
        : spacesAPI.personAvatar(userId, asked),
  );
  return picture ?? personPortrait(userId, slot);
}

export function useMemberBanner(spaceId: string, userId: string, version = 0) {
  return useVersionedPicture(`person-banner:${spaceId}:${userId}`, version, (asked) =>
    spacesAPI.memberBanner(spaceId, userId, asked),
  );
}
