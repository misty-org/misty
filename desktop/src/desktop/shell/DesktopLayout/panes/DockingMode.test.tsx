import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  createDockLeaf,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const native = vi.hoisted(() => ({ suspended: vi.fn() }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => false }));
vi.mock("@/features/app-windows", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  setBrowserWebviewsSuspended: native.suspended,
}));

const { useDockingMode } = await import("@/features/app-windows");
const { DockingMode, LockedPageCover } = await import("./DockingMode");

const on = () => useDockingMode.getState().on;
const escape = () =>
  act(() => void window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })));
const view = (id: string) =>
  ({ ...workspaceSurfaceFromRoute("/calendar")!, id, title: id }) as unknown as WorkspaceView;

beforeEach(() => {
  native.suspended.mockClear();
  useWorkspaceStore.getState().reset();
  useDockingMode.getState().stop();
});
afterEach(() => {
  cleanup();
  document.body.innerHTML = "";
  delete document.documentElement.dataset.pointerDragging;
});

it("hides web pages while it is on and ends on Escape", () => {
  render(<DockingMode page="a" />);
  expect(screen.queryByRole("status")).toBeNull();
  act(() => useDockingMode.getState().start());
  expect(screen.getByRole("status").textContent).toContain("locked");
  expect(native.suspended).toHaveBeenLastCalledWith(true, "docking-mode");
  escape();
  expect(on()).toBe(false);
  expect(native.suspended).toHaveBeenLastCalledWith(false, "docking-mode");
});

it("leaves Escape to a drag or an open menu first", () => {
  render(<DockingMode page="a" />);
  act(() => useDockingMode.getState().start());
  document.documentElement.dataset.pointerDragging = "true";
  escape();
  expect(on()).toBe(true);
  delete document.documentElement.dataset.pointerDragging;
  const menu = document.createElement("div");
  menu.setAttribute("role", "menu");
  menu.dataset.state = "open";
  document.body.append(menu);
  escape();
  expect(on()).toBe(true);
  menu.remove();
  escape();
  expect(on()).toBe(false);
});

it("ends when another page opens", () => {
  const { rerender } = render(<DockingMode page="a" />);
  act(() => useDockingMode.getState().start());
  rerender(<DockingMode page="a" />);
  expect(on()).toBe(true);
  rerender(<DockingMode page="b" />);
  expect(on()).toBe(false);
});

it("lets a page be dragged only when there is something to split it from", () => {
  const { container, rerender } = render(<LockedPageCover pane={createDockLeaf([view("one")])} />);
  expect(container.querySelector("[data-reorder-handle]")).toBeNull();
  expect(screen.getByText("Split this page")).toBeTruthy();
  rerender(<LockedPageCover pane={createDockLeaf([view("one"), view("two")])} />);
  expect(container.querySelector("[data-reorder-handle]")).not.toBeNull();
  expect(screen.getByText("Drag a tab to any side")).toBeTruthy();
});
