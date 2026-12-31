import { useState, type ReactElement } from "react";
import { useAuth } from "@/features/account";
import { Ban, CircleOff } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  RoleDot,
  useNotice,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { Space, SpaceMember } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { blockPerson, unblockPerson, useBlocked } from "@/features/spaces/members/blocks";
import { spaceCan, useSpaceRoles } from "./useSpaceRoles";

export function MemberRolesMenu(props: {
  space: Space;
  member: SpaceMember;
  children: ReactElement;
}) {
  const { space, member } = props;
  const roles = useSpaceRoles(space.id);
  const { user } = useAuth();
  const me = useSpacesStore((state) =>
    state.membersBySpace[space.id]?.find((item) => item.user_id === user?.id),
  );
  const [error, setError] = useState("");
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const blocked = useBlocked();
  const custom = (roles ?? []).filter((role) => !role.is_default);
  const canRole = spaceCan(space, "roles.manage") && custom.length > 0;
  const other = Boolean(user?.id) && member.user_id !== user?.id;
  if (!canRole && !other) return props.children;
  const isBlocked = Boolean(blocked.data?.some((person) => person.user_id === member.user_id));
  const setBlocked = (on: boolean) =>
    void (on ? blockPerson(member.user_id) : unblockPerson(member.user_id)).catch(() =>
      setError(
        on ? `${member.name} couldn't be blocked.` : `${member.name} couldn't be unblocked.`,
      ),
    );
  const above = space.role === "owner" || spaceCan(space, "administrator");
  const myTop = Math.max(
    0,
    ...custom.filter((role) => me?.role_ids?.includes(role.id)).map((role) => role.position),
  );
  const toggle = (roleId: string, on: boolean) => {
    const current = member.role_ids ?? [];
    const next = on ? [...new Set([...current, roleId])] : current.filter((id) => id !== roleId);
    void spacesAPI
      .setMemberRoles(space.id, member.user_id, next)
      .then(() => useSpacesStore.getState().loadMembers(space.id))
      .catch(() => setError(`${member.name}'s roles couldn't be changed.`));
  };
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>{props.children}</DropdownMenuTrigger>
      <DropdownMenuContent side="left" align="start" className="w-56">
        {(canRole ? custom : []).map((role) => (
          <MenuCheckItem
            key={role.id}
            icon={<RoleDot color={role.color} />}
            label={role.name}
            checked={Boolean(member.role_ids?.includes(role.id))}
            disabled={!above && role.position >= myTop}
            reason="Only roles below your own can be given"
            onCheckedChange={(on) => toggle(role.id, on)}
          />
        ))}
        {canRole && other ? <MenuSeparator /> : null}
        {other ? (
          isBlocked ? (
            <MenuItem icon={CircleOff} label="Unblock" onSelect={() => setBlocked(false)} />
          ) : (
            <MenuItem icon={Ban} label="Block" danger onSelect={() => setBlocked(true)} />
          )
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
