import { expect, it, vi } from "vitest";
import { sharedRouteOf, sharedWorkspacePath } from "./shared_route";

vi.mock("@/desktop/shell/DesktopLayout/navbar/shell_modes", () => ({
  globalPagePath: (page: string) => (page === "workbench" ? "/build" : `/${page}`),
}));

it("opens a shared workspace, and one of its chats", () => {
  expect(sharedRouteOf(sharedWorkspacePath("s", "w"))).toEqual({
    spaceId: "s",
    workspaceId: "w",
    chatId: undefined,
  });
  expect(sharedRouteOf(sharedWorkspacePath("s", "w", "c"))?.chatId).toBe("c");
});

it("leaves every other page alone", () => {
  const path = sharedWorkspacePath("s", "w");
  expect(sharedRouteOf(undefined)).toBeUndefined();
  expect(sharedRouteOf(path.split("?")[0])).toBeUndefined();
  expect(sharedRouteOf(`/elsewhere?${path.split("?")[1]}`)).toBeUndefined();
  expect(sharedRouteOf(sharedWorkspacePath("s", "../w"))).toBeUndefined();
  expect(sharedRouteOf(sharedWorkspacePath("s", "w", "a b"))?.chatId).toBeUndefined();
});
