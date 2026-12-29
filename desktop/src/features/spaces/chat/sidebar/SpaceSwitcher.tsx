import type { SpaceAttentionMark } from "@/shell/shell_navigation_port";
import { Layers, Plus } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { create } from "zustand";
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

/** The Space's picture as a folder: a click opens or folds it, and a right-click opens the Space's menu. */
export interface SpaceFolder {
  open: boolean;
  onToggle(): void;
  /** The page in front belongs to the Space while its folder hides it. */
  active: boolean;
  /** What waits on the pages the folder hides. */
  count: number;
}

export function SpaceSwitcher({
  side = "left",
  value,
  onSelect,
  counts,
  folder,
}: {
  side?: "left" | "right";
  value?: string | null;
  onSelect: (spaceId: string | null) => void;
  counts: { total: number; bySpace: Map<string, SpaceAttentionMark> };
  folder?: SpaceFolder;
}) {
  const open = useSpaceSwitcher((state) => state.open);
  const setOpen = useSpaceSwitcher((state) => state.setOpen);
  const spaces = useSpacesStore((state) => state.spaces);
  const invitationsCount = useSpacesStore((state) => state.invitations.length);
  const currentId = value ?? spaces[0]?.id ?? null;
  const space = spaces.find((item) => item.id === currentId) ?? spaces[0];
  const name = space ? spaceNavigationName(space) : "Spaces";
  // Without a Space there is nothing to fold, so the picture opens the menu that makes one.
  const fold = space ? folder : undefined;
  const label = fold ? name : `Switch Space, ${name}`;
  const waiting = [
    fold?.count ? `${fold.count} unread` : "",
    counts.total > 0 ? `${counts.total} new in other Spaces` : "",
  ].filter(Boolean);
  const description = [fold ? (fold.open ? "Open" : "Folded") : "", ...waiting]
    .filter(Boolean)
    .join(", ");
  useShortcutHandler("app.switch_space", () => setOpen(!open));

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
      <DropdownMenuTrigger
        asChild
        {...(fold && {
          onPointerDown: (event) => event.preventDefault(),
          onClick: fold.onToggle,
          onKeyDown: (event) => {
            const menu = event.key === "ContextMenu" || (event.shiftKey && event.key === "F10");
            if (!menu && event.key !== "Enter" && event.key !== " ") return;
            event.preventDefault();
            if (menu) setOpen(true);
            else if (!event.repeat) fold.onToggle();
          },
          onContextMenu: (event) => {
            event.preventDefault();
            setOpen(true);
          },
        })}
      >
        <IconButton
          label={label}
          hint={fold ? `${name}. Right-click to switch Space` : undefined}
          aria-current={fold?.active ? "page" : undefined}
          tooltipSide={inwardSide[side]}
          data-misty-window-drag-block="true"
          aria-description={description || undefined}
          className="relative"
        >
          {space ? (
            <SpaceAvatar
              space={space}
              className={fold ? "size-full rounded-[inherit]" : "size-6 rounded-md"}
            />
          ) : (
            <Layers />
          )}
          <IndicatorDot count={counts.total + (fold?.count ?? 0)} className="top-0.5 right-0.5" />
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        kind="card"
        side={inwardSide[side]}
        align="start"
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
          {spaces.length > 0 ? <DropdownMenuSeparator /> : null}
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
