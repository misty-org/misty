import type { SpaceConversation } from "./conversation_types";
import type { SpaceMember } from "./member_types";
import type { SpacePermission, SpaceRoleDef } from "./role_types";
import type { Space } from "./space_types";

const memberDefaults: SpacePermission[] = [
  "messages.read",
  "messages.write",
  "messages.react",
  "threads.create",
  "attachments.upload",
  "voice.connect",
  "voice.speak",
  "voice.video",
  "voice.screen",
  "storage.view_own_usage",
  "space.leave",
  "direct.start",
];

export function spaceCan(space: Space | undefined, permission: SpacePermission): boolean {
  if (!space) return false;
  if (
    space.is_personal &&
    [
      "administrator",
      "space.invite",
      "roles.manage",
      "members.remove",
      "direct.start",
      "space.transfer",
      "space.delete",
    ].includes(permission)
  )
    return false;
  if (space.role === "owner") return true;
  const granted = space.permissions ?? memberDefaults;
  return granted.includes("administrator") || granted.includes(permission);
}

export function memberRoles(member: SpaceMember | undefined, roles: SpaceRoleDef[] | undefined) {
  if (!member?.role_ids?.length || !roles) return [];
  return roles.filter((role) => !role.is_default && member.role_ids!.includes(role.id));
}

export function memberColor(member: SpaceMember | undefined, roles: SpaceRoleDef[] | undefined) {
  return memberRoles(member, roles).find((role) => role.color)?.color ?? "";
}

export const peopleWithRole = (members: readonly SpaceMember[] | undefined, roleId: string) =>
  (members ?? []).filter((member) => member.role_ids?.includes(roleId));

/** Which of a Space's roles this person can change and give: those below their own highest. */
export function roleRights(
  space: Space,
  roles: readonly SpaceRoleDef[] | undefined,
  myRoleIds: readonly string[] | undefined,
) {
  const custom = (roles ?? []).filter((role) => !role.is_default);
  const everyone = (roles ?? []).find((role) => role.is_default);
  const above = space.role === "owner" || spaceCan(space, "administrator");
  const canRoles = spaceCan(space, "roles.manage");
  const top = Math.max(
    0,
    ...(roles ?? []).filter((role) => myRoleIds?.includes(role.id)).map((role) => role.position),
  );
  return {
    custom,
    everyone,
    canRoles,
    canGive: (role: SpaceRoleDef) => above || role.position < top,
    editable: (role: SpaceRoleDef) =>
      canRoles && (above || role.position < top || (role.is_default && top > 0)),
  };
}

export const withRole = (roleIds: readonly string[] | undefined, roleId: string, has: boolean) =>
  has ? [...new Set([...(roleIds ?? []), roleId])] : (roleIds ?? []).filter((id) => id !== roleId);

/** The order after a role moved one place up or down, or nothing when it can't. */
export function movedRole(custom: readonly SpaceRoleDef[], roleId: string, by: -1 | 1) {
  const order = custom.map((item) => item.id);
  const from = order.indexOf(roleId);
  const to = from + by;
  if (from < 0 || to < 0 || to >= order.length) return undefined;
  [order[from], order[to]] = [order[to]!, order[from]!];
  return order;
}

/** What someone is in a Space, in words. */
export function memberLine(member: SpaceMember, roles: readonly SpaceRoleDef[], me: boolean) {
  const named =
    member.role === "owner"
      ? ["Owner"]
      : roles
          .filter((role) => !role.is_default && member.role_ids?.includes(role.id))
          .sort((left, right) => right.position - left.position)
          .map((role) => role.name);
  const line = named.length ? named.join(", ") : "Member";
  return me ? `${line}, you` : line;
}

const holds = (role: SpaceRoleDef, member: SpaceMember) =>
  role.is_default || Boolean(member.role_ids?.includes(role.id));

/** What a member may do across the Space, by the roles they have. */
export function memberCan(
  member: SpaceMember,
  roles: readonly SpaceRoleDef[],
  permission: SpacePermission,
): boolean {
  return (
    member.role === "owner" ||
    roles.some(
      (role) =>
        holds(role, member) &&
        (role.permissions.includes("administrator") || role.permissions.includes(permission)),
    )
  );
}

/** Who sees a channel. What it says of a person counts over their roles, and roles over everyone. */
export function channelReaders(
  channel: Pick<SpaceConversation, "overwrites">,
  members: readonly SpaceMember[],
  roles: readonly SpaceRoleDef[],
): SpaceMember[] {
  const read = "messages.read";
  return members.filter((member) => {
    if (member.role === "owner" || memberCan(member, roles, "administrator")) return true;
    let sees = memberCan(member, roles, read);
    const own = roles.filter((role) => holds(role, member));
    const steps = [
      (channel.overwrites ?? []).filter((item) =>
        own.some((role) => role.is_default && role.id === item.role_id),
      ),
      (channel.overwrites ?? []).filter((item) =>
        own.some((role) => !role.is_default && role.id === item.role_id),
      ),
      (channel.overwrites ?? []).filter((item) => item.user_id === member.user_id),
    ];
    for (const step of steps) {
      if (step.some((item) => item.allow.includes(read))) sees = true;
      else if (step.some((item) => item.deny.includes(read))) sees = false;
    }
    return sees;
  });
}
