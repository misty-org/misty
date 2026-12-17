import { expect, it, vi } from "vitest";
import type { WorkspaceCatalog } from "./catalog";
import { simulatorPath, simulatorWorkspace, openSimulatorTab } from "./simulator_tab";
const reveal = vi.hoisted(() => vi.fn());
vi.mock("@/features/app-windows", () => ({ spaceWindow: () => ({ spaceId: "other" }) }));
vi.mock("@/desktop/shell/DesktopLayout/use_shell_navigation", () => ({
  revealDestination: reveal,
}));
vi.mock("@/desktop/shell/DesktopLayout/shell_modes", () => ({
  localPagePath: (space: string | null) =>
    space ? "/spaces/" + space + "/workbench" : "/home/workbench",
}));
vi.mock("./catalog", () => ({ workspacePath: vi.fn() }));
const id = "local-00000000-0000-0000-0000-000000000001";
const catalog: WorkspaceCatalog = {
  groupBy: "none",
  items: [
    {
      id,
      name: "Work",
      status: "todo",
      lastActivityAt: 1,
      visitedAt: 1,
    },
  ],
};
it("resolves only the exact local route, current space and non-archived workspace", () => {
  const route = simulatorPath("alpha", id);
  expect(simulatorWorkspace("alpha", route, catalog)?.id).toBe(id);
  for (const path of [
    route + "&simulator=" + id,
    route + "&device=private",
    route + "#other",
    route + "?x",
    simulatorPath("alpha", "unknown"),
  ]) {
    expect(simulatorWorkspace("alpha", path, catalog)).toBeUndefined();
  }
  expect(simulatorWorkspace("other", route, catalog)).toBeUndefined();
  expect(simulatorWorkspace(null, route, catalog)).toBeUndefined();
  expect(simulatorWorkspace("alpha", route, { ...catalog, items: [] })).toBeUndefined();
  expect(
    simulatorWorkspace("alpha", route, {
      ...catalog,
      items: [{ ...catalog.items[0]!, archived: true }],
    }),
  ).toBeUndefined();
  openSimulatorTab("alpha", id, vi.fn());
  expect(reveal).not.toHaveBeenCalled();
});
