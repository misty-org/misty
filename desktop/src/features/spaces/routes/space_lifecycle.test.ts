import type { Space } from "@/features/spaces/api/dto/entities";
import { describe, expect, it } from "vitest";
import { canManageSpaceLifecycle, spaceNavigationName } from "@misty/work/spaces/space_lifecycle";

describe("Space lifecycle", () => {
  it("lets the owner rename, invite, delete and transfer, but not leave", () => {
    const space = spaceFixture();
    expect(canManageSpaceLifecycle(space, "rename")).toBe(true);
    expect(canManageSpaceLifecycle(space, "invite")).toBe(true);
    expect(canManageSpaceLifecycle(space, "delete")).toBe(true);
    expect(canManageSpaceLifecycle(space, "transfer")).toBe(true);
    expect(canManageSpaceLifecycle(space, "leave")).toBe(false);
  });
  it("lets a member only leave", () => {
    const space = spaceFixture({ role: "member" });
    expect(canManageSpaceLifecycle(space, "leave")).toBe(true);
    expect(canManageSpaceLifecycle(space, "delete")).toBe(false);
  });
  it("names a Space by its own name", () => {
    expect(spaceNavigationName(spaceFixture({ name: "Project" }))).toBe("Project");
  });
});

function spaceFixture(patch: Partial<Space> = {}): Space {
  return {
    id: "space-1",
    owner_user_id: "owner",
    name: "Space",
    role: "owner",
    member_count: 1,
    pending_count: 0,
    is_shared: false,
    created_at: "2026-09-03T00:00:00Z",
    updated_at: "2026-09-03T00:00:00Z",
    ...patch,
  };
}
