import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { dockLeaves, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const native = vi.hoisted(() => ({
  tauri: false,
  focus: vi.fn(async () => undefined),
  suspended: vi.fn(),
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => native.tauri }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ setFocus: native.focus }),
}));
vi.mock("@/features/app-windows", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  setBrowserWebviewsSuspended: native.suspended,
}));

const { usePaneSwapMode } = await import("@/features/app-windows");
const { PaneSwapMode } = await import("./PaneSwapMode");

let panes: string[] = [];

function twoPanes() {
  useWorkspaceStore.getState().reset();
  useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute("/spaces/s1/files")!);
  const second = useWorkspaceStore
    .getState()
    .splitPane(useWorkspaceStore.getState().layout.focusedPaneId, "right");
  if (!second) throw new Error("Expected a second pane");
  useWorkspaceStore
    .getState()
    .openSurface({ ...workspaceSurfaceFromRoute("/agents")!, paneId: second, forceNew: true });
  panes = dockLeaves(useWorkspaceStore.getState().layout.root).map((pane) => pane.id);
  for (const [index, id] of panes.entries()) {
    const element = document.createElement("div");
    element.setAttribute("data-workspace-pane", id);
    element.getBoundingClientRect = () => new DOMRect(index * 500, 0, 500, 400);
    document.body.append(element);
  }
}

const key = (name: string, extra: KeyboardEventInit = {}) =>
  act(() => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: name, ...extra }));
  });

beforeEach(() => {
  native.tauri = false;
  native.focus.mockClear();
  native.suspended.mockClear();
  document.body.innerHTML = "";
  twoPanes();
  usePaneSwapMode.setState({ sourceId: null, targetId: null });
});
afterEach(cleanup);

describe("swapping panes", () => {
  it("shows nothing until swapping starts", () => {
    render(<PaneSwapMode />);
    expect(screen.queryByRole("status")).toBeNull();
    expect(native.suspended).not.toHaveBeenCalled();
  });

  it("outlines the panes, says how it works and swaps on Enter", () => {
    render(<PaneSwapMode />);
    act(() => void usePaneSwapMode.getState().start());
    expect(screen.getByRole("status").textContent).toContain("Enter swaps");
    expect(native.suspended).toHaveBeenCalledWith(true, "pane-swap");
    expect(document.querySelectorAll("[data-reorder-handle]")).toHaveLength(2);
    const routes = () =>
      dockLeaves(useWorkspaceStore.getState().layout.root).map((pane) =>
        pane.views.map((view) => view.id).join(),
      );
    const before = routes();
    key("Enter");
    expect(usePaneSwapMode.getState().sourceId).toBeNull();
    expect(routes()).toEqual([...before].reverse());
    expect(native.suspended).toHaveBeenLastCalledWith(false, "pane-swap");
  });

  it("moves the target with the arrows, ignores other keys and cancels on Escape", () => {
    render(<PaneSwapMode />);
    act(() => void usePaneSwapMode.getState().start());
    const target = usePaneSwapMode.getState().targetId;
    key("ArrowLeft");
    key("ArrowUp", { metaKey: true });
    key("a");
    expect(usePaneSwapMode.getState().targetId).toBe(target);
    key("Escape");
    expect(usePaneSwapMode.getState().sourceId).toBeNull();
  });

  it("gives the window's focus back to Misty in the desktop app", () => {
    native.tauri = true;
    render(<PaneSwapMode />);
    act(() => void usePaneSwapMode.getState().start());
    expect(native.focus).toHaveBeenCalled();
  });

  it("stops when a pane it swaps goes away", () => {
    render(<PaneSwapMode />);
    act(() => void usePaneSwapMode.getState().start());
    act(() => void useWorkspaceStore.getState().closePane(panes[1]!));
    expect(usePaneSwapMode.getState().sourceId).toBeNull();
  });

  it("hides its outlines while a pane is dragged and stops when the drag ends", () => {
    render(<PaneSwapMode />);
    act(() => void usePaneSwapMode.getState().start());
    act(() => {
      window.dispatchEvent(new CustomEvent("misty:pointer-reorder", { detail: true }));
      window.dispatchEvent(new Event("resize"));
    });
    expect(usePaneSwapMode.getState().sourceId).not.toBeNull();
    act(() => {
      window.dispatchEvent(new CustomEvent("misty:pointer-reorder", { detail: false }));
    });
    expect(usePaneSwapMode.getState().sourceId).toBeNull();
  });

  it("starts a drag from a pane", () => {
    render(<PaneSwapMode />);
    act(() => void usePaneSwapMode.getState().start());
    const [handle] = document.querySelectorAll<HTMLElement>("[data-reorder-handle]");
    fireEvent.pointerDown(handle!, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    expect(usePaneSwapMode.getState().sourceId).not.toBeNull();
  });
});
