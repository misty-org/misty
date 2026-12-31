import { Bell, BellOff, LogOut, Settings2, UserPlus, UsersRound } from "lucide-react";
import type { Space } from "@/features/spaces/api/dto/entities";
import type { ReactNode } from "react";
import {
  DropdownMenuSeparator,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  ProfileCardGroup,
} from "@misty-ui/desktop";
import {
  MUTE_DURATIONS,
  isOverrideMuted,
  setMutedWithNotice,
  setTargetNoticeLevel,
  spaceNoticeKey,
  useMessageNotices,
} from "@/shared/lib/messageNotices";
import { canManageSpaceLifecycle } from "@misty/work/spaces/spaceLifecycle";
import { spaceSettingsPages } from "@misty/work/spaces/spaceSettingsPages";
import { spaceCan } from "@/features/spaces/roles/useSpaceRoles";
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
  const noticeKey = spaceNoticeKey(space.id);
  const muted = useMessageNotices(
    (state) =>
      state.value.muted.includes(space.id) || isOverrideMuted(state.value.overrides?.[noticeKey]),
  );
  const spaceLevel = useMessageNotices(
    (state) => state.value.overrides?.[noticeKey]?.level ?? "default",
  );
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
        <MenuSubmenu icon={Bell} label="Notifications">
          {(
            [
              { value: "default", label: "Use default" },
              { value: "all", label: "All messages" },
              { value: "mentions", label: "Mentions only" },
              { value: "off", label: "Nothing" },
            ] as const
          ).map((option) => (
            <MenuCheckItem
              key={option.value}
              label={option.label}
              checked={spaceLevel === option.value}
              closeOnSelect
              onCheckedChange={() => setTargetNoticeLevel(noticeKey, option.value, space.name)}
            />
          ))}
        </MenuSubmenu>
        {muted ? (
          <MenuItem
            icon={<Bell />}
            label="Unmute Space"
            onSelect={() => setMutedWithNotice(space.id, false, "this Space")}
          />
        ) : (
          <MenuSubmenu icon={BellOff} label="Mute Space">
            {MUTE_DURATIONS.map((dur) => (
              <MenuItem
                key={dur.label}
                label={`For ${dur.label}`}
                onSelect={() => setMutedWithNotice(space.id, true, space.name, dur.ms, dur.label)}
              />
            ))}
            <MenuSeparator />
            <MenuItem
              label="Until I turn it back on"
              onSelect={() => setMutedWithNotice(space.id, true, space.name)}
            />
          </MenuSubmenu>
        )}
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
