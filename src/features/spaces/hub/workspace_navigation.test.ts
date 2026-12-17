import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { createHubWorkspace, selectHubWorkspace, useHubWorkspaces } from "./workspace_navigation";
import { workspaceStorageKey } from "./hub_workspaces";

afterEach(() => {
  cleanup();
  localStorage.removeItem(workspaceStorageKey("one"));
  localStorage.removeItem(workspaceStorageKey("two"));
});
it("retains the Hub and sidebar selection across mounts while isolating Spaces", () => {
  const hub = renderHook(() => useHubWorkspaces("one"));
  const list = renderHook(() => useHubWorkspaces("one"));
  const other = renderHook(() => useHubWorkspaces("two"));
  act(() => createHubWorkspace("one"));
  expect(hub.result.current).toBe(list.result.current);
  expect(list.result.current.activeId).toBe(hub.result.current.workspaces[1]?.id);
  expect(other.result.current.workspaces).toHaveLength(1);
  act(() => selectHubWorkspace("one", "ws-1"));
  act(() => selectHubWorkspace("one", "missing"));
  expect(hub.result.current.activeId).toBe("ws-1");
  list.unmount();
  hub.unmount();
  const reopened = renderHook(() => useHubWorkspaces("one"));
  expect(reopened.result.current.workspaces).toHaveLength(2);
  expect(reopened.result.current.activeId).toBe("ws-1");
});
