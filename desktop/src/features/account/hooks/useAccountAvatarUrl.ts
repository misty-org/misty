import { personPortrait } from "@/shared/lib/personPortrait";
import { seedPicture, useVersionedPicture } from "@/shared/lib/versionedPicture";
import { accountFetchAvatar } from "@/features/account/sessions/useAccountStore";

export function seedAccountAvatar(accountId: string, avatarVersion: number, url: string) {
  seedPicture(`person:${accountId}`, avatarVersion, url);
}

export function useAccountAvatarUrl(
  accountId: string | null | undefined,
  avatarVersion: number | null | undefined,
  portraitSlot?: number | null,
): string {
  const version = accountId && avatarVersion && avatarVersion > 0 ? avatarVersion : 0;
  return (
    useVersionedPicture(`person:${accountId ?? ""}`, version, accountFetchAvatar) ??
    personPortrait(accountId ?? "", portraitSlot) ??
    ""
  );
}
