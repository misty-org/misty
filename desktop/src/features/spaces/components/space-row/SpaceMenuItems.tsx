import { BellOff, LogOut, Settings2, UserPlus, UsersRound } from "lucide-react";
import type { Space } from "@/features/spaces/api/dto/entities";
import type { ReactNode } from "react";
import { DropdownMenuSeparator, MenuCheckItem, MenuItem, ProfileCardGroup } from "@misty/ui";
import { setMutedWithNotice, useMessageNotices } from "@/shared/lib/message_notices";
import { canManageSpaceLifecycle } from "@/features/spaces/routes/space_lifecycle";
import { spaceSettingsPages } from "@/features/spaces/settings/space_settings_pages";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import type { SpaceDialog } from "./SpaceDialogs";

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
