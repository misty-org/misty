import type { SpaceAttentionMark } from "@/shell/shell_navigation_port";
import { Layers, Plus } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { create } from "zustand";
import { useAuth } from "@/features/account";
import {
  canChangeSpacePicture,
  GlobalCreateSpaceDialog,
  SpaceAvatar,
  SpaceDialogs,
  SpaceInvitations,
  spaceNavigationName,
  SpaceSettingsItems,
  spaceTone,
  useSpacePictureEditor,
  useSpacesStore,
  type Space,
  type SpaceDialog,
} from "@/features/spaces";
import { useAccountDirectory } from "@/features/spaces/messages";
import { useShortcutHandler } from "@/features/shortcuts";
import {
  CountMark,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  IconButton,
  IndicatorDot,
  inwardSide,
  MenuCheckItem,
  MenuItem,
  MenuTrigger,
  ProfileCardBanner,
  ProfileCardGroup,
  ProfileCardHeader,
  ProfileCardName,
  StateMark,
} from "@misty/ui";

export const useSpaceSwitcher = create<{ open: boolean; setOpen(open: boolean): void }>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

function memberLine(count?: number) {
  if (typeof count !== "number") return undefined;
  return count === 1 ? "1 member" : `${count} members`;
}

function SpaceEditorHost({
  space,
  onCloseMenu,
  children,
}: {
  space: Space;
  onCloseMenu: () => void;
  children: (controls: {
    onDialog: (dialog: SpaceDialog) => void;
    onEditPicture?: () => void;
  }) => ReactNode;
}) {
  const [dialog, setDialog] = useState<SpaceDialog>(null);
  const close = useCallback(() => setDialog(null), []);
  const picture = useSpacePictureEditor(space);
  const onEditPicture = canChangeSpacePicture(space)
    ? () => {
        onCloseMenu();
        window.setTimeout(picture.open, 0);
      }
    : undefined;
  return (
    <>
      {children({ onDialog: setDialog, onEditPicture })}
      <SpaceDialogs space={space} open={dialog} onClose={close} />
      {picture.dialog}
    </>
  );
}

export function SpaceSwitcher({
  compact = false,
  side = "left",
  value,
  onSelect,
  isolated = false,
  alternative,
  counts,
}: {
  compact?: boolean;
  side?: "left" | "right";
  value?: string | null;
  onSelect: (spaceId: string | null) => void;
  isolated?: boolean;
  alternative?: { label: string; selected: boolean; onSelect(): void };
  counts: { total: number; bySpace: Map<string, SpaceAttentionMark> };
}) {
  const [localOpen, setLocalOpen] = useState(false);
  const storeOpen = useSpaceSwitcher((state) => state.open);
  const setStoreOpen = useSpaceSwitcher((state) => state.setOpen);
  const open = isolated ? localOpen : storeOpen;
  const setOpen = isolated ? setLocalOpen : setStoreOpen;
  const spaces = useSpacesStore((state) => state.spaces);
  const invitationsCount = useSpacesStore((state) => state.invitations.length);
  const currentId = value ?? spaces[0]?.id ?? null;
  const space = alternative?.selected
    ? undefined
    : (spaces.find((item) => item.id === currentId) ?? spaces[0]);
  const name = space
    ? spaceNavigationName(space)
    : alternative?.selected
      ? alternative.label
      : "Spaces";
  const label = `Switch Space, ${name}`;
  const { user } = useAuth();
  const { conversations } = useAccountDirectory(user?.id ?? "");
  const dmUnread = (conversations ?? []).reduce(
    (n, dm) => n + Math.max(0, dm.last_seq - dm.read_seq),
    0,
  );
  const activity = counts.total + dmUnread > 0;
  useShortcutHandler("app.switch_space", () => setOpen(!open), !isolated);

  // An invitation can switch the window without selecting a picker row.
  const previousId = useRef(currentId);
  useEffect(() => {
    if (currentId !== previousId.current) setOpen(false);
    previousId.current = currentId;
  }, [currentId, setOpen]);

  const close = useCallback(() => setOpen(false), [setOpen]);
  const pickSpace = (picked: Space) => {
    close();
    onSelect(picked.id);
  };
  const renderMenu = (
    createSpace: () => void,
    controls?: { onDialog: (dialog: SpaceDialog) => void; onEditPicture?: () => void },
  ) => (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      {compact ? (
        <DropdownMenuTrigger asChild>
          <IconButton
            label={label}
            tooltipSide={inwardSide[side]}
            data-misty-window-drag-block="true"
            aria-description={activity ? "Space activity" : undefined}
            className="relative"
          >
            {space ? <SpaceAvatar space={space} className="size-5" /> : <Layers />}
            {activity && <IndicatorDot className="top-1 right-1" />}
          </IconButton>
        </DropdownMenuTrigger>
      ) : (
        <MenuTrigger
          heading
          label={label}
          data-misty-window-drag-block="true"
          value={
            <>
              {name}
              {activity && (
                <StateMark
                  kind="unread"
                  label="Space activity"
                  className="inline-grid align-middle"
                />
              )}
            </>
          }
        />
      )}
      <DropdownMenuContent
        kind="card"
        side={compact ? inwardSide[side] : "bottom"}
        align={compact || side === "left" ? "start" : "end"}
        aria-label="Switch Space"
        className="max-w-[calc(100vw-var(--spacing)*4)]"
      >
        {space && controls ? (
          <>
            <ProfileCardBanner tone={spaceTone(space.id)} />
            <ProfileCardHeader
              face={
                <SpaceAvatar
                  space={space}
                  className="size-18 rounded-2xl"
                  fallbackClassName="text-display"
                />
              }
              onFaceEdit={controls.onEditPicture}
              faceEditLabel="Change picture"
            />
            <ProfileCardName name={name} line={memberLine(space.member_count)} />
            <SpaceSettingsItems space={space} onDialog={controls.onDialog} card />
          </>
        ) : null}
        <ProfileCardGroup scroll>
          {spaces.map((item) => {
            const mark = counts.bySpace.get(item.id);
            const attention =
              mark && mark.count > 0 ? (
                <CountMark count={mark.count} label={`${mark.count} unread`} />
              ) : mark?.state ? (
                <StateMark kind={mark.state} />
              ) : undefined;
            return (
              <MenuCheckItem
                key={item.id}
                checked={item.id === space?.id}
                closeOnSelect
                icon={
                  <SpaceAvatar
                    space={item}
                    className="size-5 rounded-sm"
                    fallbackClassName="text-micro"
                  />
                }
                label={spaceNavigationName(item)}
                count={attention}
                onSelect={() => pickSpace(item)}
              />
            );
          })}
          {alternative ? (
            <MenuCheckItem
              icon={Layers}
              label={alternative.label}
              checked={alternative.selected}
              closeOnSelect
              onSelect={alternative.onSelect}
            />
          ) : null}
          {spaces.length > 0 || alternative ? <DropdownMenuSeparator /> : null}
          <MenuItem
            icon={<Plus />}
            label="New Space"
            onSelect={() => window.setTimeout(createSpace, 0)}
          />
        </ProfileCardGroup>
        {invitationsCount > 0 ? (
          <ProfileCardGroup>
            <SpaceInvitations />
          </ProfileCardGroup>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );

  return (
    <GlobalCreateSpaceDialog>
      {(createSpace) =>
        space ? (
          <SpaceEditorHost space={space} onCloseMenu={close}>
            {(controls) => renderMenu(createSpace, controls)}
          </SpaceEditorHost>
        ) : (
          renderMenu(createSpace)
        )
      }
    </GlobalCreateSpaceDialog>
  );
}
