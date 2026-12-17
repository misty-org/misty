import { LogIn, Settings } from "lucide-react";
import { useContext, useEffect, useState } from "react";
import { RailAccountContext } from "./SidebarAccountBar";
import {
  Button,
  DropdownMenu,
  DropdownMenuTrigger,
  FaceEdit,
  IconButton,
  RailAudioControls,
  Text,
  Tooltip,
  useNotice,
} from "@misty/ui";
import { BannerDialog, useAccountPictureEditor } from "@/features/account";
import { CallAudioControls } from "@/features/voice";
import { preloadSettingsWorkspace } from "@/features/settings";
import { pickFile } from "@/shared/lib/file_pick";
import { PICTURE_TYPES } from "@/shared/lib/square_png";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { AccountNavButton } from "./NavRail";
import { AccountMenu } from "./AccountMenu";
import { CustomStatusDialog, useMyShownPresence, useStatusMirror } from "@/features/presence";

const rowButtonClass =
  "flex h-auto min-h-8 min-w-0 shrink items-center gap-2 rounded-lg py-0 pr-2.5 pl-1";

export function AccountIsland(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onOpenAccountSettings: () => void;
  settingsOpen: boolean;
  onSettingsClick: () => void;
  sessionExpired?: boolean;
  onSignIn: (again: boolean) => void;
}) {
  const rail = useContext(RailAccountContext);
  const collapsed = useSidebarCollapsedStore((state) => state.collapsed) || rail !== null;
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
  const accountControl =
    expired && collapsed ? (
      <IconButton label="Sign in" onClick={() => props.onSignIn(true)}>
        <LogIn />
      </IconButton>
    ) : expired ? (
      <Button
        variant="quiet"
        className="mr-auto border-0"
        onClick={() => props.onSignIn(expired)}
      >
        <Text bare tone="default">
          Sign in
        </Text>
      </Button>
    ) : (
      <DropdownMenu open={props.open} onOpenChange={props.onOpenChange} modal={false}>
        <span className="relative flex min-w-0 shrink">
          <Tooltip content="Account">
            <DropdownMenuTrigger asChild>
              <AccountNavButton
                open={props.open}
                showAccountName={!collapsed}
                presence={presence}
                className={collapsed ? "size-8 p-0" : rowButtonClass}
              />
            </DropdownMenuTrigger>
          </Tooltip>
          {!collapsed && (
            <span className="absolute inset-y-0 left-1 my-auto size-7">
              <FaceEdit onEdit={picture.open} label="Edit picture" />
            </span>
          )}
        </span>
        <AccountMenu
          onClose={() => props.onOpenChange(false)}
          onOpenAccountSettings={props.onOpenAccountSettings}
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

  const audioControl = expired ? null : rail ? (
    <RailAudioControls call={rail.call}>
      <CallAudioControls quiet reverse={collapsed} />
    </RailAudioControls>
  ) : (
    <CallAudioControls quiet reverse={collapsed} />
  );

  const settingsControl = (
    <IconButton
      label="Settings"
      aria-pressed={props.settingsOpen}
      onPointerEnter={() => void preloadSettingsWorkspace().catch(() => undefined)}
      onFocus={() => void preloadSettingsWorkspace().catch(() => undefined)}
      onClick={props.onSettingsClick}
    >
      <Settings />
    </IconButton>
  );

  const actionsControl = (
    <div
      className={
        collapsed
          ? "flex flex-col items-center gap-0.5"
          : "ml-auto flex flex-none items-center gap-0.5"
      }
    >
      {collapsed ? (
        <>
          {settingsControl}
          {audioControl}
        </>
      ) : (
        <>
          {audioControl}
          {settingsControl}
        </>
      )}
    </div>
  );

  return (
    <div
      className={
        collapsed ? "flex flex-col items-center gap-1" : "flex h-8 shrink-0 items-center gap-1.5"
      }
      data-browser-toolbar
      data-sidebar
      data-misty-window-drag-block="true"
      data-account-island="true"
    >
      {collapsed ? actionsControl : accountControl}
      <BannerDialog file={bannerFile} onClose={() => setBannerFile(null)} />
      {picture.dialog}
      <CustomStatusDialog open={statusOpen} onOpenChange={setStatusOpen} />
      {collapsed ? accountControl : actionsControl}
    </div>
  );
}
