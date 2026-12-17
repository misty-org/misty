import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { useSidebarWidthStore } from "@/shell/sidebar_width";

const native = vi.hoisted(() => ({
  tauri: false,
  tracking: vi.fn(),
  suspended: vi.fn(),
  modernStyle: vi.fn(async () => undefined),
  lights: vi.fn(async () => undefined),
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => native.tauri }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: "window-main" }) }));
vi.mock("@/native/runtime", () => ({
  enableModernWindowStyle: native.modernStyle,
  setTrafficLightsVisible: native.lights,
  trafficLightOffsetDefault: { x: 0, y: 0 },
  trafficLightRestY: 10,
}));
vi.mock("@/features/app-windows", () => ({
  setBrowserPointerTrackingEnabled: native.tracking,
  setBrowserWebviewsSuspended: native.suspended,
}));

const { SidebarDrawer } = await import("./SidebarDrawer");

const box = { left: 0, top: 0, right: 300, bottom: 800, width: 300, height: 800, x: 0, y: 0 };
const realRect = Element.prototype.getBoundingClientRect;

function show(side: "left" | "right" = "left") {
  return render(
    <SidebarDrawer side={side} gridColumn={1} footer={<span>Profile</span>}>
      <span>Sidebar rows</span>
    </SidebarDrawer>,
  );
}

const drawer = (container: HTMLElement) =>
  container.querySelector<HTMLElement>(".misty-sidebar-drawer")!;

function pointer(x: number, y = 100) {
  act(() => {
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: x, clientY: y }));
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  native.tauri = false;
  for (const fn of [native.tracking, native.suspended, native.modernStyle, native.lights])
    fn.mockClear();
  Element.prototype.getBoundingClientRect = function () {
    return (
      this.hasAttribute("data-sidebar-hidden") ? { ...box, top: 730, height: 70 } : box
    ) as DOMRect;
  };
  HTMLElement.prototype.setPointerCapture = () => undefined;
  useSidebarCollapsedStore.setState({ collapsed: false });
  useSidebarWidthStore.setState({ width: 320 });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  Element.prototype.getBoundingClientRect = realRect;
});

describe("the sidebar drawer", () => {
  it.each(["left", "right"] as const)(
    "reserves only the %s rail for Herdr while preserving the saved sidebar preference",
    (side) => {
      const drawerWith = (railOnly: boolean) => (
        <SidebarDrawer
          railOnly={railOnly}
          side={side}
          gridColumn={1}
          rail={<button>Modes</button>}
          footer={<span>Profile</span>}
        >
          <span>Sidebar rows</span>
        </SidebarDrawer>
      );
      const { container, rerender } = render(drawerWith(true));
      pointer(side === "left" ? 3 : 297);
      expect(drawer(container).dataset.collapsed).toBe("true");
      expect(drawer(container).dataset.revealed).toBeUndefined();
      expect(screen.getByText("Sidebar rows").closest("[inert]")).not.toBeNull();
      expect(screen.getByRole("button", { name: "Modes" }).closest("[inert]")).toBeNull();
      expect(screen.queryByRole("separator")).toBeNull();
      expect(useSidebarCollapsedStore.getState().collapsed).toBe(false);
      rerender(drawerWith(false));
      expect(screen.getByRole("separator", { name: "Resize sidebar" })).toBeTruthy();
    },
  );
  it("shows the sidebar and its footer while open", () => {
    const { container } = show();
    expect(screen.getByText("Sidebar rows")).toBeTruthy();
    expect(screen.getByText("Profile")).toBeTruthy();
    expect(drawer(container).dataset.collapsed).toBeUndefined();
    expect(screen.getByRole("separator", { name: "Resize sidebar" })).toBeTruthy();
  });

  it.each(["left", "right"] as const)(
    "keeps the %s profile available through collapse and peek",
    (side) => {
      const { container } = show(side);
      const profile = screen.getByText("Profile");
      act(() => useSidebarCollapsedStore.setState({ collapsed: true }));
      expect(screen.getByText("Sidebar rows").closest("[inert]")).not.toBeNull();
      expect(profile.closest('[inert], [aria-hidden="true"], .invisible')).toBeNull();
      const edge = side === "left" ? 3 : 297;
      pointer(edge, 760);
      expect(drawer(container).dataset.revealed).toBeUndefined();
      pointer(edge);
      expect(drawer(container).dataset.revealed).toBe("true");
      pointer(600);
      act(() => void vi.advanceTimersByTime(200));
      expect(drawer(container).dataset.revealed).toBeUndefined();
      expect(screen.getByText("Profile")).toBe(profile);
      expect(profile.closest('[inert], [aria-hidden="true"], .invisible')).toBeNull();
      act(() => useSidebarCollapsedStore.setState({ collapsed: false }));
      expect(screen.getByText("Profile")).toBe(profile);
    },
  );

  it("slides out from the window's edge while hidden, and back once the pointer leaves", () => {
    useSidebarCollapsedStore.setState({ collapsed: true });
    const { container } = show();
    expect(native.tracking).toHaveBeenCalledWith(true);
    expect(screen.queryByRole("separator")).toBeNull();
    pointer(3);
    expect(drawer(container).dataset.revealed).toBe("true");
    expect(native.suspended).toHaveBeenCalledWith(true, "sidebar-reveal");
    pointer(150);
    act(() => void vi.advanceTimersByTime(500));
    expect(drawer(container).dataset.revealed).toBe("true");
    pointer(600);
    pointer(650);
    act(() => void vi.advanceTimersByTime(200));
    expect(drawer(container).dataset.revealed).toBeUndefined();
  });

  it("leaves the Space rail in place while the sidebar is hidden", () => {
    useSidebarCollapsedStore.setState({ collapsed: true });
    render(
      <SidebarDrawer side="left" gridColumn={1} rail={<span>Space rail</span>}>
        <span>Sidebar rows</span>
      </SidebarDrawer>,
    );
    expect(screen.getByText("Space rail").closest("[inert]")).toBeNull();
    expect(screen.getByText("Sidebar rows").closest("[inert]")).not.toBeNull();
  });

  it("peeks from the sidebar's edge beside the Space rail, not from the rail", () => {
    useSidebarCollapsedStore.setState({ collapsed: true });
    const { container } = render(
      <SidebarDrawer side="left" gridColumn={1} rail={<span>Space rail</span>}>
        <span>Sidebar rows</span>
      </SidebarDrawer>,
    );
    pointer(3);
    expect(drawer(container).dataset.revealed).toBeUndefined();
    pointer(303);
    expect(drawer(container).dataset.revealed).toBe("true");
  });

  it("restores a hidden sidebar by dragging its revealed edge", () => {
    useSidebarCollapsedStore.setState({ collapsed: true });
    show();
    pointer(3);
    const handle = screen.getByRole("separator", { name: "Resize sidebar" });
    fireEvent.pointerDown(handle, { button: 0, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 400 });
    fireEvent.pointerUp(handle);
    expect(useSidebarCollapsedStore.getState().collapsed).toBe(false);
    expect(useSidebarWidthStore.getState().width).toBeGreaterThan(320);
  });

  it("follows the pointer over native pages too", () => {
    useSidebarCollapsedStore.setState({ collapsed: true });
    const { container } = show("right");
    act(() => {
      window.dispatchEvent(new CustomEvent("misty:browser-pointer", { detail: { x: 296, y: 50 } }));
      window.dispatchEvent(
        new CustomEvent("misty:browser-pointer", { detail: { x: Number.NaN, y: 50 } }),
      );
    });
    expect(drawer(container).dataset.revealed).toBe("true");
  });

  it("stops revealing once the sidebar is pinned open again", () => {
    useSidebarCollapsedStore.setState({ collapsed: true });
    const { container, unmount } = show();
    pointer(3);
    act(() => useSidebarCollapsedStore.setState({ collapsed: false }));
    expect(drawer(container).dataset.revealed).toBeUndefined();
    unmount();
    expect(native.tracking).toHaveBeenLastCalledWith(false);
  });

  it("resizes when its edge is dragged, and puts the width back on a double click", () => {
    show();
    const handle = screen.getByRole("separator", { name: "Resize sidebar" });
    fireEvent.pointerDown(handle, { button: 2 });
    expect(native.suspended).not.toHaveBeenCalledWith(true, "sidebar-resize");
    fireEvent.pointerDown(handle, { button: 0, pointerId: 1 });
    expect(native.suspended).toHaveBeenCalledWith(true, "sidebar-resize");
    fireEvent.pointerMove(handle, { clientX: 400 });
    expect(useSidebarWidthStore.getState().width).toBeGreaterThan(320);
    fireEvent.pointerUp(handle);
    expect(native.suspended).toHaveBeenCalledWith(false, "sidebar-resize");
    fireEvent.doubleClick(handle);
    expect(useSidebarWidthStore.getState().width).toBe(320);
  });

  it("hides the sidebar when dragged far enough in", () => {
    show();
    const handle = screen.getByRole("separator", { name: "Resize sidebar" });
    fireEvent.pointerDown(handle, { button: 0, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 20 });
    expect(useSidebarCollapsedStore.getState().collapsed).toBe(true);
    expect(native.suspended).toHaveBeenCalledWith(true, "sidebar-toggle");
    act(() => void vi.advanceTimersByTime(400));
    expect(native.suspended).toHaveBeenCalledWith(false, "sidebar-toggle");
  });

  it("keeps the Mac's window buttons in place while the sidebar shows or hides", () => {
    native.tauri = true;
    const { unmount } = show();
    expect(native.modernStyle).toHaveBeenCalled();
    act(() => useSidebarCollapsedStore.setState({ collapsed: true }));
    unmount();
    expect(native.lights).not.toHaveBeenCalled();
    expect(native.modernStyle).toHaveBeenCalledTimes(2);
  });
});
