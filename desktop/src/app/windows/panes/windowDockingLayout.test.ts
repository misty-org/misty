import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { defaultDockingLayout, useDockingLayoutStore } from "@app/shell/dockingLayout";
import { useWorkspaceStore } from "@app/windows/tabs/useWorkspaceStore";
import { useWindowDockingLayout } from "./useWindowDockingLayout";
import { parseWorkspaceRecord } from "@app/windows/tabs/workspaceRecord";
import { partialWorkspaceStore } from "@app/windows/tabs/workspaceStorePersistence";
import { browserWorkspaceStoreVersion } from "@app/windows/recovery/workspaceRecoveryStorage";

beforeEach(() => {
  useDockingLayoutStore.setState({ initialLayout: defaultDockingLayout });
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
