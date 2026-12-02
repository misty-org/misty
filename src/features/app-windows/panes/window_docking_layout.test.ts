import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { defaultDockingLayout, useDockingLayoutStore } from "@/app/shell/docking_layout";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import { useWindowDockingLayout } from "./use_window_docking_layout";
import { parseWorkspaceRecord } from "@/features/app-windows/tabs/workspace_record";
import { partialWorkspaceStore } from "@/features/app-windows/tabs/workspace_store_persistence";
import { browserWorkspaceStoreVersion } from "@/features/app-windows/recovery/workspace_recovery_storage";

beforeEach(() => {
  useDockingLayoutStore.setState({ initialLayout: defaultDockingLayout, savedLayouts: [] });
  useWorkspaceStore.getState().reset();
});
afterEach(cleanup);

it.each(["left", "right"] as const)("preserves the %s tab side in saved workspaces", (side) => {
  const store = useWorkspaceStore.getState();
  store.setWindowDockingLayout({ navigation: side === "left" ? "right" : "left", tabs: side });
  const saved = JSON.stringify({
    version: browserWorkspaceStoreVersion,
    state: partialWorkspaceStore(useWorkspaceStore.getState()),
  });
  store.reset();
  useWorkspaceStore.setState(parseWorkspaceRecord(saved));
  const { result } = renderHook(useWindowDockingLayout);
  expect(result.current.tabs).toBe(side);
});

it.each(["top", "bottom"])("moves tabs saved on the %s edge into the left sidebar", (edge) => {
  useWorkspaceStore.setState({ dockingLayout: { navigation: "left", tabs: edge } as never });
  const { result } = renderHook(useWindowDockingLayout);
  expect(result.current).toEqual({ tabs: "left", navigation: "right" });
});
