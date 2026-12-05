import type { Space } from "@/features/spaces/api/dto/entities";
import { canManageSpaceLifecycle } from "@/features/spaces/routes/default_space";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";

export type SpaceSettingsPage = "overview" | "people" | "agents" | "roles";

export function spaceSettingsPages(space: Space): SpaceSettingsPage[] {
  const pages: SpaceSettingsPage[] = [];
  if (canEditSpace(space) || canDeleteSpace(space)) pages.push("overview");
  if (!space.is_default) pages.push("people");
  pages.push("agents");
  if (!space.is_default && spaceCan(space, "roles.manage")) pages.push("roles");
  return pages;
}

export function canEditSpace(space: Space): boolean {
  return spaceCan(space, "space.rename");
}

export function canDeleteSpace(space: Space): boolean {
  return space.role === "owner" && canManageSpaceLifecycle(space, "delete");
}
