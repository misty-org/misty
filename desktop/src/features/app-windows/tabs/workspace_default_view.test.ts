import { expect, it } from "vitest";
import { createDefaultWorkspaceView } from "./workspace_default_view";
it("opens every new tab in Build", () => {
  expect(createDefaultWorkspaceView()).toMatchObject({
    surfaceId: "work",
    route: "/build",
    placeholder: true,
  });
});
it("allocates independent identities", () => {
  const first = createDefaultWorkspaceView(),
    second = createDefaultWorkspaceView();
  expect(first.surfaceId).toBe("work");
  expect(first.id).not.toBe(second.id);
  expect(first.instanceKey).not.toBe(second.instanceKey);
});
