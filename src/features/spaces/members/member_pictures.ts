import { pictureFor, useVersionedPicture } from "@/shared/lib/versioned_picture";
import { spacesAPI } from "@/features/spaces/api/api";

export function memberPicture(userId: string, version: number) {
  return pictureFor(`person:${userId}`, version, () => spacesAPI.personAvatar(userId));
}

export function useMemberPicture(userId: string, version = 0) {
  return useVersionedPicture(`person:${userId}`, version, () => spacesAPI.personAvatar(userId));
}
