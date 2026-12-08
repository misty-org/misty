import { BellOff, LogOut, Plus, Settings2, UserPlus, UsersRound } from "lucide-react";
import type { Space } from "@/features/spaces/api/dto/entities";
import { switchSpaceWindow } from "@/features/app-windows";
import type { ReactNode } from "react";
import { DropdownMenuSeparator, MenuCheckItem, MenuItem, ProfileCardGroup } from "@misty/ui";
import { setMutedWithNotice, useMessageNotices } from "@/shared/lib/message_notices";
import {
  canManageSpaceLifecycle,
  spaceNavigationName,
} from "@/features/spaces/routes/space_lifecycle";
import { spaceSettingsPages } from "@/features/spaces/settings/space_settings_pages";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { SpaceAvatar } from "@/features/spaces/components/SpaceAvatar";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import type { SpaceDialog } from "./SpaceDialogs";

export function SpaceMenuItems(props: {
  space: Space;
  onDialog: (dialog: SpaceDialog) => void;
  onCreate: () => void;
}) {
  const { space, onDialog } = props;
  const spaces = useSpacesStore((state) => state.spaces);
  const later = (run: () => void) => () => window.setTimeout(run, 0);
  const spaceList = (
    <>
      {spaces.map((item) => {
        const here = item.id === space.id;
        return (
          <MenuCheckItem
            key={item.id}
            checked={here}
            closeOnSelect
            onSelect={() => {
              if (!here) switchSpaceWindow(item.id);
            }}
            icon={
              <SpaceAvatar
                space={item}
                className="size-6 rounded-md"
                fallbackClassName="text-micro font-semibold"
              />
            }
            label={spaceNavigationName(item)}
          />
        );
      })}
    </>
  );
  return (
    <>
      {spaceList}
      <MenuItem icon={<Plus />} label="New Space" onSelect={later(props.onCreate)} />
      <DropdownMenuSeparator />
      <SpaceSettingsItems space={space} onDialog={onDialog} />
    </>
  );
}

export function SpaceMenuGroup(props: { card?: boolean; first?: boolean; children: ReactNode }) {
  if (props.card) return <ProfileCardGroup>{props.children}</ProfileCardGroup>;
  return (
    <>
      {props.first ? null : <DropdownMenuSeparator />}
      {props.children}
    </>
  );
}

export function SpaceSettingsItems(props: {
  space: Space;
  onDialog: (dialog: SpaceDialog) => void;
  card?: boolean;
}) {
  const { space, onDialog, card } = props;
  const muted = useMessageNotices((state) => state.value.muted.includes(space.id));
  const later = (run: () => void) => () => window.setTimeout(run, 0);
  const pages = spaceSettingsPages(space);
  const canInvite = spaceCan(space, "space.invite");
  const canLeave = space.role !== "owner" && canManageSpaceLifecycle(space, "leave");
  const settings = pages.some((page) => page !== "people");
  const hasOwn = canInvite || settings || pages.includes("people");
  return (
    <>
      {hasOwn ? (
        <SpaceMenuGroup card={card} first>
          {canInvite ? (
            <MenuItem
              icon={<UserPlus />}
              label="Invite people"
              onSelect={later(() => onDialog("invite"))}
            />
          ) : null}
          {settings ? (
            <MenuItem
              icon={<Settings2 />}
              label="Preferences"
              onSelect={later(() => onDialog(pages[0]!))}
            />
          ) : pages.includes("people") ? (
            <MenuItem
              icon={<UsersRound />}
              label="People"
              onSelect={later(() => onDialog("people"))}
            />
          ) : null}
        </SpaceMenuGroup>
      ) : null}
      <SpaceMenuGroup card={card} first={!hasOwn}>
        <MenuCheckItem
          icon={<BellOff />}
          label="Mute notifications"
          checked={muted}
          onSelect={() => setMutedWithNotice(space.id, !muted, "this Space")}
        />
        {canLeave ? (
          <MenuItem
            icon={<LogOut />}
            label="Leave Space"
            onSelect={later(() => onDialog("leave"))}
          />
        ) : null}
      </SpaceMenuGroup>
    </>
  );
}
