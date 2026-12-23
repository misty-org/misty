import { expect, it } from "vitest";
import { reconcileGroupIdentities } from "./group_identity";
import { createDockLeaf, dockLeaves } from "@/features/app-windows/panes/dock_tree";
import type { WorkspaceLayout, WorkspaceView } from "@/features/app-windows/tabs/workspace_views";
const tab = (id: string) =>
  ({
    id,
    groupKey: "tool:agents",
    title: id,
    surfaceId: "agents",
    instanceKey: id,
    route: "/agents",
    sidebarVisible: true,
    state: null,
    createdAt: 1,
    lastFocusedAt: 1,
  }) as WorkspaceView;
const layout = (a: WorkspaceView[], b: WorkspaceView[] = []): WorkspaceLayout => ({
  focusedPaneId: "a",
  root: {
    type: "split",
    id: "split",
    direction: "horizontal",
    ratio: 0.5,
    first: { ...createDockLeaf(a), id: "a" },
    second: { ...createDockLeaf(b), id: "b" },
  },
});
const panes = (value: WorkspaceLayout) => dockLeaves(value.root);
it("migration creates stable shared group identities without converting titles to aliases", () => {
  const a = reconcileGroupIdentities(layout([tab("one"), tab("two")]));
  const b = reconcileGroupIdentities(layout([tab("one"), tab("two")]));
  expect(panes(a)[0].views[0].groupInstanceId).toBe(panes(b)[0].views[1].groupInstanceId);
  expect(panes(a)[0].views.map((t) => t.title)).toEqual(["one", "two"]);
});
it("full moves retain identity, partial moves split, and merges use destination identity", () => {
  const initial = reconcileGroupIdentities(layout([tab("one"), tab("two")]));
  const [one, two] = panes(initial)[0].views;
  const moved = reconcileGroupIdentities(layout([], [one, two]), initial);
  expect(panes(moved)[1].views[0].groupInstanceId).toBe(one.groupInstanceId);
  const split = reconcileGroupIdentities(layout([one], [two]), initial);
  const splitId = panes(split)[1].views[0].groupInstanceId;
  expect(splitId).not.toBe(one.groupInstanceId);
  const merged = reconcileGroupIdentities(layout([], [one, panes(split)[1].views[0]]), split);
  expect(panes(merged)[1].views.every((t) => t.groupInstanceId === splitId)).toBe(true);
});
