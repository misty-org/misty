import { act, renderHook, cleanup } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { invokeShortcutCommand, canInvokeShortcutCommand } from "@features/settings/shortcuts";
import { useFileCommands } from "./useFileCommands";

const current = vi.hoisted(() => ({ source: undefined as unknown }));
const view = vi.hoisted(() => ({ focused: true }));
vi.mock("@app/windows", async () =>
  (await import("@/tests/mocks/viewFocus")).viewFocusMock(() => view.focused),
);
vi.mock("./workspaceFileTarget", () => ({ useFileTarget: { getState: () => current } }));

const run = (id: string) => invokeShortcutCommand("workspace." + id);
const owner = {
  scope: "alpha",
  viewId: "tab",
  workspaceId: "one",
  root: "/test",
  account: "local",
};
function setup() {
  const source = { ...owner, id: "one", open: vi.fn(), run: vi.fn(), recent: () => [] };
  current.source = source;
  const explorer = {
    source,
    owner,
    pending: false,
    request: undefined,
  } as unknown as Parameters<typeof useFileCommands>[0];
  const simulator = vi.fn();
  const { result, rerender } = renderHook(
    ({ state, git, blocked }) => useFileCommands(state, git, blocked, simulator),
    { initialProps: { state: explorer, git: true, blocked: false } },
  );
  const tree = { focus: vi.fn(), search: vi.fn(), copy: vi.fn(), toggleDotfiles: vi.fn() };
  const update = (patch: Partial<typeof explorer> = {}, git = true, blocked = false) =>
    rerender({ state: { ...explorer, ...patch }, git, blocked });
  return { result, update, source, tree, simulator };
}
afterEach(() => {
  cleanup();
  view.focused = true;
});
it("defers text search through tab recovery exactly once, scoped to the same checkout", () => {
  const { result, update, source, tree } = setup();
  expect(run("search_files")).toBe(true);
  expect(source.open).toHaveBeenCalledOnce();
  update({ request: { root: owner.root }, source: undefined });
  result.current.current = tree;
  update({ request: { root: owner.root } });
  update({ request: { root: owner.root } });
  expect(tree.search).toHaveBeenCalledOnce();
  for (const id of ["show_explorer", "copy_path", "copy_relative_path", "toggle_dotfiles"])
    expect(run(id)).toBe(true);
  expect(tree.focus).toHaveBeenCalledOnce();
  expect(tree.copy.mock.calls).toEqual([[true], [false]]);
  expect(tree.toggleDotfiles).toHaveBeenCalledOnce();
  current.source = { ...source };
  expect(run("show_explorer")).toBe(false);
  expect(run("copy_path")).toBe(false);
});
it("drops queued actions on a root change and keeps other panes out", () => {
  const { result, update, tree } = setup();
  act(() => {
    run("search_files");
  });
  result.current.current = tree;
  update({ owner: { ...owner, root: "/other" }, request: { root: "/other" } });
  expect(tree.search).not.toHaveBeenCalled();
  view.focused = false;
  update();
  expect(run("show_simulator")).toBe(false);
  expect(run("search_files")).toBe(false);
});
it("routes through the existing review and agent choice guards, and opens changes beside a dirty editor", () => {
  const { update, source, simulator } = setup();
  update({}, false);
  expect(canInvokeShortcutCommand("workspace.show_changes")).toBe(false);
  update({ pending: true });
  expect(run("choose_local_agent")).toBe(false);
  expect(run("show_changes")).toBe(true);
  update({}, true, true);
  expect(run("show_changes")).toBe(false);
  expect(source.run.mock.calls).toEqual([["review"]]);
  source.run.mockClear();
  update();
  expect(run("show_changes")).toBe(true);
  expect(run("choose_local_agent")).toBe(true);
  expect(source.run.mock.calls).toEqual([["review"], ["agent"]]);
  update({ source: undefined, owner: undefined });
  expect(run("show_explorer")).toBe(false);
  expect(run("show_simulator")).toBe(true);
  expect(simulator).toHaveBeenCalledOnce();
});
