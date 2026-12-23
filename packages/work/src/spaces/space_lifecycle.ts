import type { Space } from "./space_types";

export function canManageSpaceLifecycle(
  space: Space | undefined,
  action: "rename" | "invite" | "leave" | "delete" | "transfer",
): boolean {
  if (!space || space.is_personal) return false;
  if (action === "leave") return space.role !== "owner";
  return space.role === "owner";
}

export function spaceNavigationName(space: Pick<Space, "name">): string {
  return space.name;
}
