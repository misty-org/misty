import type { SpaceAttentionMark } from "@app/shell/shellNavigationPort";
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
} from "@features/spaces";
import { useShortcutHandler } from "@features/settings/shortcuts";
import {
  Button,
  CountMark,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  IconButton,
  IndicatorDot,
  inwardSide,
  MenuCheckItem,
  MenuChevron,
  MenuItem,
  Text,
  ProfileCardBanner,
  ProfileCardGroup,
  ProfileCardHeader,
  ProfileCardName,
  StateMark,
} from "@misty-ui/desktop";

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
  side = "left",
  variant = "rail",
  value,
  onSelect,
  counts,
}: {
  side?: "left" | "right";
  variant?: "rail" | "bar";
  value?: string | null;
  onSelect: (spaceId: string | null) => void;
  counts: { total: number; bySpace: Map<string, SpaceAttentionMark> };
}) {
  const open = useSpaceSwitcher((state) => state.open);
  const setOpen = useSpaceSwitcher((state) => state.setOpen);
  const spaces = useSpacesStore((state) => state.spaces);
  const invitationsCount = useSpacesStore((state) => state.invitations.length);
  const currentId = value ?? spaces[0]?.id ?? null;
  const space = spaces.find((item) => item.id === currentId) ?? spaces[0];
  const name = space ? spaceNavigationName(space) : "Spaces";
  const label = `Switch Space, ${name}`;
  const description = counts.total > 0 ? `${counts.total} new in other Spaces` : undefined;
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
      <DropdownMenuTrigger asChild>
        {variant === "bar" ? (
          <Button
            variant="quiet"
            type="button"
            data-space-switcher="bar"
            data-misty-window-drag-block="true"
            aria-label={label}
            aria-description={description}
            className="relative max-w-48 gap-1.5"
          >
            {space ? (
              <SpaceAvatar
                space={space}
                className="size-5 shrink-0 rounded-sm"
                fallbackClassName="text-micro"
              />
            ) : (
              <Layers aria-hidden className="shrink-0" />
            )}
            <Text size="control" weight="medium" tone="default">
              {name}
            </Text>
            {counts.total > 0 ? (
              <CountMark count={counts.total} label={`${counts.total} new in other Spaces`} />
            ) : null}
            <MenuChevron />
          </Button>
        ) : (
          <IconButton
            label={label}
            tooltipSide={inwardSide[side]}
            data-misty-window-drag-block="true"
            aria-description={description}
            className="relative"
          >
            {space ? <SpaceAvatar space={space} className="size-6 rounded-md" /> : <Layers />}
            <IndicatorDot count={counts.total} className="top-0.5 right-0.5" />
          </IconButton>
        )}
      </DropdownMenuTrigger>
      <DropdownMenuContent
        kind="card"
        side={variant === "bar" ? "bottom" : inwardSide[side]}
        align={variant === "bar" ? "end" : "start"}
        sideOffset={variant === "bar" ? 6 : undefined}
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
