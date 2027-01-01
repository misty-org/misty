import type { RoleInput, SpacePermission, SpaceRoleDef } from "./roleTypes";

export type RoleDraft = RoleInput;

function samePermissions(a: readonly SpacePermission[], b: readonly SpacePermission[]) {
  if (a.length !== b.length) return false;
  const set = new Set(a);
  return b.every((item) => set.has(item));
}

/** What a draft of a role would change about it. Everyone's role only has permissions. */
export function rolePatch(role: SpaceRoleDef, draft: RoleDraft): RoleInput {
  const patch: RoleInput = {};
  if (!role.is_default) {
    const name = draft.name?.trim().slice(0, 64);
    if (name && name !== role.name) patch.name = name;
    if (draft.color !== undefined && draft.color !== role.color) patch.color = draft.color;
    if (draft.icon !== undefined && draft.icon !== (role.icon ?? "")) patch.icon = draft.icon;
    if (draft.hoist !== undefined && draft.hoist !== role.hoist) patch.hoist = draft.hoist;
    if (draft.mentionable !== undefined && draft.mentionable !== role.mentionable)
      patch.mentionable = draft.mentionable;
  }
  if (draft.permissions && !samePermissions(draft.permissions, role.permissions))
    patch.permissions = draft.permissions;
  return patch;
}

export const withPermission = (
  permissions: readonly SpacePermission[],
  permission: SpacePermission,
  on: boolean,
) =>
  on
    ? [...new Set([...permissions, permission])]
    : permissions.filter((item) => item !== permission);
