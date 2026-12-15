import { personPortrait } from "@/shared/lib/person_portrait";
import { pictureFor, useVersionedPicture } from "@/shared/lib/versioned_picture";
import { spacesAPI } from "@/features/spaces/api/api";

export function memberPicture(userId: string, version: number) {
  return pictureFor(`person:${userId}`, version, (asked) => spacesAPI.personAvatar(userId, asked));
}

export function useMemberPicture(userId: string, version = 0, slot?: number | null) {
  const picture = useVersionedPicture(`person:${userId}`, version, (asked) =>
    spacesAPI.personAvatar(userId, asked),
  );
  return picture ?? personPortrait(userId, slot);
}
