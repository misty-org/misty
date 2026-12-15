import { personPortrait } from "@/shared/lib/person_portrait";
import { seedPicture, useVersionedPicture } from "@/shared/lib/versioned_picture";
import { accountFetchAvatar } from "@/features/account/sessions/use_account_store";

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
