import { accountAPI } from "@/features/account/api/api";
import type { AccountMeResponse } from "@/features/account/api/accountTypes";
import { useAccountBannerUrl } from "@/features/account/hooks/useAccountBannerUrl";
import { BannerDialog } from "@/features/account/profile/BannerDialog";
import { useUserStore } from "@/features/account/sessions/useUserStore";
import { Button, Surface, useNotice } from "@misty-ui/desktop";
import { useState } from "react";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { pickFile } from "@/shared/lib/filePick";
import { PICTURE_TYPES } from "@/shared/lib/squarePng";

export function AccountBannerRow({ account }: { account: AccountMeResponse }) {
  const [file, setFile] = useState<File | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  const bannerUrl = useAccountBannerUrl(account.id, account.banner_version);
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const remove = async () => {
    setError("");
    setWorking(true);
    try {
      const { banner_version } = await accountAPI.removeBanner();
      useUserStore.getState().patchMe({ banner_version });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Your banner couldn't be removed.");
    } finally {
      setWorking(false);
    }
  };
  return (
    <Row label="Banner" description="Best at 1500 by 500 pixels">
      {bannerUrl ? (
        <Surface tone="well" radius="md" className="h-9 w-27 overflow-hidden">
          <img src={bannerUrl} alt="" draggable={false} className="block size-full object-cover" />
        </Surface>
      ) : null}
      <Button
        variant="secondary"
        disabled={working}
        onClick={() =>
          void pickFile({ title: "Choose a banner", accept: PICTURE_TYPES }).then(
            (picked) => picked && setFile(picked),
          )
        }
      >
        Change
      </Button>
      {account.banner_version ? (
        <Button variant="quiet" disabled={working} onClick={() => void remove()}>
          Remove
        </Button>
      ) : null}
      <BannerDialog file={file} onClose={() => setFile(null)} />
    </Row>
  );
}
