import type { Space } from "./spaceTypes";

export function canManageSpaceLifecycle(
  space: Space | undefined,
  action: "rename" | "invite" | "leave" | "delete" | "transfer",
): boolean {
  if (!space) return false;
  if (action === "leave") return space.role !== "owner";
  return space.role === "owner";
}

export function spaceNavigationName(space: Pick<Space, "name">): string {
  return space.name;
}
