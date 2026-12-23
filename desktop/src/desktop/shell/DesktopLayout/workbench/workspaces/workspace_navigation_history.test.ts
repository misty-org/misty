import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import {
  appendHistoryEntry,
  emptyWorktreeHistory,
  findLiveWorktreeHistoryIndex,
  useWorktreeNavigation,
} from "./workspace_navigation_history";

const shortcuts = vi.hoisted(() => new Map<string, () => unknown>());
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (id: string, run: () => unknown, enabled: boolean) =>
    enabled ? shortcuts.set(id, run) : shortcuts.delete(id),
}));
afterEach(() => {
  cleanup();
  shortcuts.clear();
});
const press = (id: string) =>
  act(() => {
    shortcuts.get("workspace." + id)?.();
  });

it("keeps repeat visits, truncates the forward branch and caps the stack at fifty", () => {
  const stack = ["a", "a", "b", "a"].reduce(appendHistoryEntry, emptyWorktreeHistory);
  expect(stack.worktreeNavHistory).toEqual(["a", "b", "a"]);
  const next = appendHistoryEntry({ ...stack, worktreeNavHistoryIndex: 1 }, "c");
  expect(next.worktreeNavHistory).toEqual(["a", "b", "c"]);
  const many = Array.from({ length: 51 }, (_, index) => String(index)).reduce(
    appendHistoryEntry,
    next,
  );
  expect(many.worktreeNavHistoryIndex).toBe(49);
  expect(many.worktreeNavHistory[0]).toBe("1");
  expect(many.worktreeNavHistory[49]).toBe("50");
});

it("skips archived visits and duplicate destinations in both directions", () => {
  const stack = ["a", "b", "c", "b", "d"].reduce(appendHistoryEntry, emptyWorktreeHistory);
  const live = new Set(["a", "b"]);
  expect(findLiveWorktreeHistoryIndex(stack, undefined, live, -1)).toBe(3);
  expect(
    findLiveWorktreeHistoryIndex({ ...stack, worktreeNavHistoryIndex: 3 }, "b", live, -1),
  ).toBe(0);
  expect(
    findLiveWorktreeHistoryIndex({ ...stack, worktreeNavHistoryIndex: 1 }, "b", live, 1),
  ).toBeNull();
});
it("traverses worktrees across tabs without recording the traversal as a new visit", () => {
  const visit = vi.fn();
  const entries = [{ id: "c" }, { id: "b", archived: true }, { id: "a" }, { id: "d" }];
  const { rerender, unmount } = renderHook(
    ({ id, enabled }) => useWorktreeNavigation(id, entries, enabled, visit),
    { initialProps: { id: "a", enabled: true } },
  );
  rerender({ id: "c", enabled: true });
  press("worktree_back");
  expect(visit).toHaveBeenLastCalledWith("a");
  rerender({ id: "a", enabled: true });
  press("worktree_forward");
  expect(visit).toHaveBeenLastCalledWith("c");
  rerender({ id: "c", enabled: true });
  press("local_2");
  expect(visit).toHaveBeenLastCalledWith("a");
  expect(shortcuts.has("workspace.local_4")).toBe(false);
  rerender({ id: "a", enabled: false });
  expect(shortcuts.size).toBe(0);
  unmount();
  renderHook(() => useWorktreeNavigation("d", entries, true, visit));
  expect(shortcuts.has("workspace.worktree_back")).toBe(false);
});
