import { renderHook, cleanup } from "@testing-library/react";
import { afterEach, it, expect, vi } from "vitest";
const state = vi.hoisted(() => ({
  collapsed: true,
  toggle: vi.fn(),
  set: vi.fn(),
  commands: new Map<string, () => unknown>(),
}));
vi.mock("@/shell/sidebar_collapsed", () => ({
  useSidebarCollapsedStore: { getState: () => state },
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (name: string, handler: () => unknown, on: boolean) =>
    on ? state.commands.set(name, handler) : state.commands.delete(name),
}));
vi.mock("./preferences", () => ({ preferences: { set: state.set } }));
import { useListCommands } from "./use_list_commands";
afterEach(cleanup);
it("reveals the sidebar and folds only Projects for the current Space", () => {
  const { result, rerender } = renderHook(
    ({ hasProjects }) => useListCommands("current", true, hasProjects),
    { initialProps: { hasProjects: true } },
  );
  const focus = vi.fn();
  result.current.current = focus;
  state.commands.get("workspace.focus_list")?.();
  expect(focus).toHaveBeenCalledOnce();
  expect(state.toggle).toHaveBeenCalledOnce();
  state.collapsed = false;
  state.commands.get("workspace.toggle_projects")?.();
  expect(state.toggle).toHaveBeenCalledOnce();
  const [scope, change] = state.set.mock.calls[0]!;
  expect(scope).toBe("current");
  const original = { collapsed: ["agents"], pinned: ["local:n"], sort: "recent" };
  expect(change(original)).toEqual({ ...original, collapsed: ["agents", "projects"] });
  expect(change(change(original))).toEqual(original);
  rerender({ hasProjects: false });
  expect(state.commands.has("workspace.toggle_projects")).toBe(false);
});
