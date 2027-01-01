import { LogIn } from "lucide-react";
import { useEffect, useState } from "react";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  IconButton,
  Tooltip,
  useNotice,
} from "@misty-ui/desktop";
import { BannerDialog, useAccountPictureEditor } from "@features/account";
import { preloadSettingsWorkspace } from "@features/settings";
import { pickFile } from "@shared/lib/filePick";
import { PICTURE_TYPES } from "@shared/lib/squarePng";
import { AccountNavButton } from "./AccountNavButton";
import { AccountMenu } from "./AccountMenu";
import { CustomStatusDialog, useMyShownPresence, useStatusMirror } from "@features/spaces/presence";

export function AccountIsland(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onOpenAccountSettings: () => void;
  settingsOpen: boolean;
  onSettingsClick: () => void;
  sessionExpired?: boolean;
  onSignIn: (again: boolean) => void;
}) {
  const expired = Boolean(props.sessionExpired);
  useStatusMirror();
  const presence = useMyShownPresence();
  const picture = useAccountPictureEditor();
  const [bannerFile, setBannerFile] = useState<File | null>(null);
  const [statusOpen, setStatusOpen] = useState(false);
  const [noticeDismissed, setNoticeDismissed] = useState(false);
  useEffect(() => {
    if (!expired) setNoticeDismissed(false);
  }, [expired]);
  useNotice(expired && !noticeDismissed, {
    message: "You've been signed out. Sign in to get your Spaces and sync back.",
    action: {
      label: "Sign in",
      onSelect: () => {
        setNoticeDismissed(true);
        props.onSignIn(true);
      },
    },
    onDismiss: () => setNoticeDismissed(true),
  });
  const warmSettings = () => void preloadSettingsWorkspace().catch(() => undefined);
  const accountControl =
    expired ? (
      <IconButton label="Sign in" onClick={() => props.onSignIn(true)}>
        <LogIn />
      </IconButton>
    ) : (
      <DropdownMenu open={props.open} onOpenChange={props.onOpenChange} modal={false}>
        <span className="relative flex min-w-0 shrink">
          <Tooltip content="Account">
            <DropdownMenuTrigger asChild>
              <AccountNavButton
                open={props.open}
                presence={presence}
                onPointerEnter={warmSettings}
                onFocus={warmSettings}
              />
            </DropdownMenuTrigger>
          </Tooltip>
        </span>
        <AccountMenu
          onClose={() => props.onOpenChange(false)}
          onOpenAccountSettings={props.onOpenAccountSettings}
          onOpenSettings={props.onSettingsClick}
          onChangeBanner={() => {
            props.onOpenChange(false);
            void pickFile({ title: "Choose a banner", accept: PICTURE_TYPES }).then(
              (file) => file && setBannerFile(file),
            );
          }}
          onChangePicture={() => {
            props.onOpenChange(false);
            picture.open();
          }}
          onCustomStatus={() => {
            props.onOpenChange(false);
            setStatusOpen(true);
          }}
        />
      </DropdownMenu>
    );

  return (
    <div
      className="flex flex-col items-center"
      data-browser-toolbar
      data-sidebar
      data-misty-window-drag-block="true"
      data-account-island="true"
    >
      <div data-rail-control="account">{accountControl}</div>
      <BannerDialog file={bannerFile} onClose={() => setBannerFile(null)} />
      {picture.dialog}
      <CustomStatusDialog open={statusOpen} onOpenChange={setStatusOpen} />
    </div>
  );
}
