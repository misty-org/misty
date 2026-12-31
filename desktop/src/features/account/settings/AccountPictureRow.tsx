import type { AccountMeResponse } from "@/features/account/api/accountTypes";
import { useAccountAvatarUrl } from "@/features/account/hooks/useAccountAvatarUrl";
import { useAccountPictureEditor } from "@/features/account/hooks/UseAccountPictureEditor";
import { Avatar, AvatarFallback, AvatarImage, FaceEdit } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { avatarOutline } from "@/shared/lib/avatarDecoration";

export function AccountPictureRow({ account }: { account: AccountMeResponse }) {
  const editor = useAccountPictureEditor();
  const avatarUrl = useAccountAvatarUrl(account.id, account.avatar_version);
  return (
    <Row label="Picture">
      <span className="relative inline-flex">
        <Avatar size="lg" outline={avatarOutline(account.avatar_decoration)}>
          {avatarUrl ? <AvatarImage src={avatarUrl} alt="" /> : null}
          <AvatarFallback>{(account.username || account.email)[0]?.toUpperCase()}</AvatarFallback>
        </Avatar>
        <FaceEdit onEdit={editor.open} label="Edit picture" />
      </span>
      {editor.dialog}
    </Row>
  );
}
