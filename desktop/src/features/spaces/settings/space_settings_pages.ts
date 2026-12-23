import type { Space } from "@/features/spaces/api/dto/entities";
import { canManageSpaceLifecycle } from "@/features/spaces/routes/space_lifecycle";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";

export type SpaceSettingsPage = "overview" | "people" | "roles";

export function spaceSettingsPages(space: Space): SpaceSettingsPage[] {
  if (space.is_personal) return [];
  const pages: SpaceSettingsPage[] = [];
  if (canEditSpace(space) || canDeleteSpace(space) || canManageSecurity(space))
    pages.push("overview");
  pages.push("people");
  if (spaceCan(space, "roles.manage") || spaceCan(space, "channels.manage")) pages.push("roles");
  return pages;
}

export function canEditSpace(space: Space): boolean {
  return spaceCan(space, "space.rename");
}

export function canDeleteSpace(space: Space): boolean {
  return space.role === "owner" && canManageSpaceLifecycle(space, "delete");
}

export function canManageSecurity(space: Space): boolean {
  return spaceCan(space, "administrator");
}
