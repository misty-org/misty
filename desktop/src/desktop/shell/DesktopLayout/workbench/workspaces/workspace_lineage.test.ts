import { it, expect } from "vitest";
import { projectWorkspaceTree } from "./workspace_lineage";
import type { LocalWorkspaceEntry, WorkspaceCatalog } from "./catalog";
const entry = (
  id: string,
  parentId?: string,
  props?: Partial<LocalWorkspaceEntry>,
): LocalWorkspaceEntry => ({
  id,
  parentId,
  status: "todo",
  name: id,
  lastActivityAt: 0,
  ...props,
});
function tree(items: LocalWorkspaceEntry[], active?: string, showSleeping = false) {
  const catalog: WorkspaceCatalog = { items, groupBy: "none", showSleeping };
  return projectWorkspaceTree(catalog, active);
}
const ids = (result: ReturnType<typeof tree>) => result.ordered.map((item) => item.id);
it("orders children under the parent and resolves the nearest toggle group", () => {
  const result = tree([
    entry("leaf", "middle"),
    entry("other"),
    entry("root"),
    entry("middle", "root"),
  ]);
  expect(ids(result)).toEqual(["other", "root", "middle", "leaf"]);
  expect(result.toggleTarget("leaf")).toBe("middle");
  expect(result.toggleTarget("root")).toBe("root");
  expect(result.toggleTarget("other")).toBeUndefined();
  expect(result.canParent("root", "leaf")).toBe(false);
  expect(result.canParent("leaf", "root")).toBe(true);
});
it("keeps an active descendant reachable when folded and separates sleep from archive", () => {
  const list = [
    entry("root", undefined, { folded: true }),
    entry("child", "root"),
    entry("leaf", "child"),
    entry("away", undefined, { sleeping: true }),
    entry("archived", undefined, { archived: true }),
  ];
  expect(ids(tree(list))).toEqual(["root"]);
  expect(ids(tree(list, "leaf"))).toEqual(["root", "leaf"]);
  expect(ids(tree(list, "away"))).toEqual(["root", "away"]);
  expect(ids(tree(list, "leaf", true))).toEqual(["root", "leaf", "away"]);
});
it("does not lose rows through stale, cross-scope or circular parents", () => {
  const result = tree([
    entry("a", "b"),
    entry("b", "a"),
    entry("c", "missing"),
    entry("d", "d"),
    entry("e", "a"),
  ]);
  expect(ids(result)).toEqual(["a", "b", "c", "d", "e"]);
  expect(result.canParent("a", "missing")).toBe(false);
  expect(result.canParent("c", "d")).toBe(false);
});
it("limits depth without dropping rows or enabling a too-deep reparent", () => {
  const list = Array.from({ length: 43 }, (_, i) =>
    entry(String(i), i ? String(i - 1) : undefined),
  );
  const result = tree([...list, entry("extra")]);
  expect(new Set(ids(result)).size).toBe(44);
  expect(result.canParent("extra", "32")).toBe(false);
  expect(result.canParent("0", "extra")).toBe(false);
});
