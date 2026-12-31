import type { SpaceConversation } from "./conversationTypes";
import type { ChannelOverwrite, SpaceRoleDef } from "./roleTypes";
import { choiceOf, withChoice, withPrivate } from "./channelAccess";

export interface RoleAccess {
  everyone: boolean;
  roleIds: string[];
}

export function readAllowedRoles(
  conversation: Pick<SpaceConversation, "overwrites"> | null | undefined,
  defaultRoleId: string,
  customRoles: SpaceRoleDef[],
): RoleAccess {
  if (!conversation || !defaultRoleId) return { everyone: true, roleIds: [] };
  const everyone =
    choiceOf(conversation.overwrites, { kind: "role", id: defaultRoleId }, "messages.read") !==
    "deny";
  if (everyone) return { everyone: true, roleIds: [] };
  const roleIds = customRoles
    .filter(
      (role) =>
        choiceOf(conversation.overwrites, { kind: "role", id: role.id }, "messages.read") ===
        "allow",
    )
    .map((role) => role.id);
  return { everyone: false, roleIds };
}

export function applyRoleAccess(
  overwrites: ChannelOverwrite[] | undefined,
  defaultRoleId: string,
  customRoles: SpaceRoleDef[],
  access: RoleAccess,
  keepIn?: string,
): ChannelOverwrite[] {
  let next = withPrivate(overwrites, defaultRoleId, !access.everyone, keepIn);
  for (const role of customRoles) {
    const allowed = !access.everyone && access.roleIds.includes(role.id);
    const current = choiceOf(next, { kind: "role", id: role.id }, "messages.read");
    if (allowed && current !== "allow")
      next = withChoice(next, { kind: "role", id: role.id }, "messages.read", "allow");
    else if (!allowed && current === "allow")
      next = withChoice(next, { kind: "role", id: role.id }, "messages.read", "inherit");
  }
  return next;
}

export function accessChanged(before: RoleAccess, after: RoleAccess) {
  return (
    before.everyone !== after.everyone ||
    before.roleIds.length !== after.roleIds.length ||
    before.roleIds.some((id) => !after.roleIds.includes(id))
  );
}

export function toggledRole(access: RoleAccess, roleId: string, checked: boolean): RoleAccess {
  if (!checked) return { ...access, roleIds: access.roleIds.filter((id) => id !== roleId) };
  if (access.everyone) return { everyone: false, roleIds: [roleId] };
  return access.roleIds.includes(roleId)
    ? access
    : { ...access, roleIds: [...access.roleIds, roleId] };
}
