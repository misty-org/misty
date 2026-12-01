import { pictureFor, useVersionedPicture } from "@/shared/lib/versioned_picture";
import { spacesApi } from "../api/api";

export function memberPicture(userId: string, version: number) {
  return pictureFor(`person:${userId}`, version, () => spacesApi.personAvatar(userId));
}

export function useMemberPicture(userId: string, version = 0) {
  return useVersionedPicture(`person:${userId}`, version, () => spacesApi.personAvatar(userId));
}
