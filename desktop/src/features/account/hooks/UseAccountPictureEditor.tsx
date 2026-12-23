import { personPortraits } from "@/shared/lib/person_portrait";
import { usePictureEditor } from "@/shared/hooks/UsePictureEditor";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { accountAPI } from "@/features/account/api/api";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { seedAccountAvatar, useAccountAvatarUrl } from "./use_account_avatar_url";

const portraits = personPortraits.map((src, index) => ({ src, label: "Portrait " + (index + 1) }));

export function useAccountPictureEditor() {
  const me = useUserStore((state) => state.me);
  const src = useAccountAvatarUrl(me?.id, me?.avatar_version);
  const id = me?.id ?? "";
  return usePictureEditor({
    previewKey: `person:${id}`,
    src: src || null,
    portraits,
    outline: avatarOutline(me?.avatar_decoration) ?? null,
    uploadPicture: async (png, url) => {
      const { avatar_version } = await accountAPI.uploadAvatar(png);
      seedAccountAvatar(id, avatar_version, url);
      useUserStore.getState().patchMe({ avatar_version });
    },
    saveOutline: async (outline) => {
      await accountAPI.setAvatarDecoration(outline ? { outline } : {});
    },
    showOutline: (outline) =>
      useUserStore.getState().patchMe({ avatar_decoration: outline ? { outline } : {} }),
    removePicture: me?.avatar_version
      ? async () => {
          const { avatar_version } = await accountAPI.removeAvatar();
          useUserStore.getState().patchMe({ avatar_version });
        }
      : undefined,
  });
}
