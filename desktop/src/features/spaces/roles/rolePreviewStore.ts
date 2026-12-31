import { create } from "zustand";
import type {
  ChannelOverwrite,
  SpacePermission,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";

interface RolePreviewState {
  roleIdBySpace: Record<string, string>;
  startPreview(spaceId: string, roleId: string): void;
  exitPreview(spaceId: string): void;
}

/**
 * Strictly client-side visual preview ("View Space as role").
 * The server always enforces the caller's real permissions on every request.
 */
export const useRolePreviewStore = create<RolePreviewState>((set) => ({
  roleIdBySpace: {},
  startPreview: (spaceId, roleId) =>
    set((state) => ({
      roleIdBySpace: { ...state.roleIdBySpace, [spaceId]: roleId },
    })),
  exitPreview: (spaceId) =>
    set((state) => {
      if (!(spaceId in state.roleIdBySpace)) return state;
      const next = { ...state.roleIdBySpace };
      delete next[spaceId];
      return { roleIdBySpace: next };
    }),
}));

export function usePreviewRoleId(spaceId: string): string | undefined {
  return useRolePreviewStore((state) => state.roleIdBySpace[spaceId]);
}

export function previewRolePermissions(
  roles: readonly SpaceRoleDef[] | undefined,
  previewRoleId: string,
  overwrites?: readonly ChannelOverwrite[],
): Set<SpacePermission> {
  const everyone = roles?.find((item) => item.is_default);
  const picked = roles?.find((item) => item.id === previewRoleId);
  const perms = new Set<SpacePermission>([
    ...(everyone?.permissions ?? []),
    ...(picked?.permissions ?? []),
  ]);
  if (perms.has("administrator")) return perms;
  if (overwrites?.length) {
    const everyoneOw = everyone
      ? overwrites.find((ow) => ow.role_id && ow.role_id === everyone.id)
      : undefined;
    if (everyoneOw) {
      for (const p of everyoneOw.deny) perms.delete(p);
      for (const p of everyoneOw.allow) perms.add(p);
    }
    if (picked && !picked.is_default) {
      const pickedOw = overwrites.find((ow) => ow.role_id && ow.role_id === picked.id);
      if (pickedOw) {
        for (const p of pickedOw.deny) perms.delete(p);
        for (const p of pickedOw.allow) perms.add(p);
      }
    }
  }
  return perms;
}
