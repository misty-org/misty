import type { Space } from "./spaceTypes";
import { canManageSpaceLifecycle } from "./spaceLifecycle";
import { spaceCan } from "./spaceRights";

export type SpaceSettingsPage = "overview" | "people" | "roles" | "moderation";

export function spaceSettingsPages(space: Space): SpaceSettingsPage[] {
  const pages: SpaceSettingsPage[] = [];
  if (canEditSpace(space) || canDeleteSpace(space) || canManageSecurity(space))
    pages.push("overview");
  pages.push("people");
  if (spaceCan(space, "roles.manage") || spaceCan(space, "channels.manage")) pages.push("roles");
  if (
    space.role === "owner" ||
    spaceCan(space, "administrator") ||
    spaceCan(space, "audit_log.view") ||
    spaceCan(space, "members.remove") ||
    spaceCan(space, "members.ban") ||
    spaceCan(space, "messages.manage")
  )
    pages.push("moderation");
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
