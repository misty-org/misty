import { cleanup, renderHook } from "@testing-library/react";
import type { PointerEvent as ReactPointerEvent } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({ tauri: true, startDragging: vi.fn(async () => undefined) }));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => native.tauri }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ startDragging: native.startDragging }),
}));

const { useTitlebarPointerHandlers } = await import("./use_titlebar_pointer_handlers");

const bar = document.createElement("div");
const button = document.createElement("button");

function press(
  extra: Partial<{ button: number; detail: number; target: Element; x: number; y: number }> = {},
) {
  const preventDefault = vi.fn();
  return {
    event: {
      button: extra.button ?? 0,
      detail: extra.detail ?? 1,
      target: extra.target ?? bar,
      clientX: extra.x ?? 10,
      clientY: extra.y ?? 10,
      preventDefault,
    } as unknown as ReactPointerEvent<HTMLElement>,
    preventDefault,
  };
}

function setup(platform: "macos" | "windows" | "linux" | "web") {
  const pseudo = vi.fn(async () => undefined);
  const maximize = vi.fn(async () => undefined);
  const { result } = renderHook(() =>
    useTitlebarPointerHandlers(platform as never, pseudo, maximize),
  );
  return { handlers: result.current, pseudo, maximize };
}

beforeEach(() => {
  native.tauri = true;
  native.startDragging.mockClear();
  vi.useFakeTimers();
  vi.setSystemTime(1_000_000);
});
afterEach(() => {
  vi.useRealTimers();
  cleanup();
});

describe("dragging the window by its title bar", () => {
  it("starts a drag from a plain press on an unknown platform", () => {
    const { handlers } = setup("web");
    const { event, preventDefault } = press();
    handlers.handleDesktopTitlebarPointerDown(event);
    expect(preventDefault).toHaveBeenCalled();
    expect(native.startDragging).toHaveBeenCalledTimes(1);
  });

  it("ignores other buttons, double presses and presses on controls", () => {
    const { handlers } = setup("web");
    handlers.startTitlebarDrag(press({ button: 2 }).event);
    handlers.startTitlebarDrag(press({ detail: 2 }).event);
    handlers.startTitlebarDrag(press({ target: button }).event);
    expect(native.startDragging).not.toHaveBeenCalled();
  });

  it("does nothing native in a browser", () => {
    native.tauri = false;
    const { handlers, pseudo } = setup("macos");
    const { event, preventDefault } = press();
    handlers.handleDesktopTitlebarPointerDown(event);
    handlers.startTitlebarDrag(press().event);
    expect(preventDefault).toHaveBeenCalled();
    expect(native.startDragging).not.toHaveBeenCalled();
    expect(pseudo).not.toHaveBeenCalled();
  });

  it("zooms the window on a Mac when the bar is pressed twice", () => {
    const { handlers, pseudo, maximize } = setup("macos");
    handlers.handleDesktopTitlebarPointerDown(press().event);
    vi.advanceTimersByTime(200);
    handlers.handleDesktopTitlebarPointerDown(press().event);
    expect(native.startDragging).toHaveBeenCalledTimes(1);
    expect(pseudo).toHaveBeenCalledTimes(1);
    expect(maximize).not.toHaveBeenCalled();
    vi.advanceTimersByTime(800);
    handlers.handleDesktopTitlebarPointerDown(press().event);
    expect(native.startDragging).toHaveBeenCalledTimes(2);
    handlers.handleDesktopTitlebarPointerDown(press({ button: 1 }).event);
    handlers.handleDesktopTitlebarPointerDown(press({ target: button }).event);
    expect(native.startDragging).toHaveBeenCalledTimes(2);
  });

  it.each(["windows", "linux"] as const)("maximizes on %s when the bar is pressed twice", (os) => {
    const { handlers, pseudo, maximize } = setup(os);
    handlers.handleDesktopTitlebarPointerDown(press().event);
    handlers.handleDesktopTitlebarPointerDown(press().event);
    expect(maximize).toHaveBeenCalledTimes(1);
    expect(pseudo).not.toHaveBeenCalled();
    handlers.handleDesktopTitlebarPointerDown(press({ button: 2 }).event);
    handlers.handleDesktopTitlebarPointerDown(press({ target: button }).event);
    expect(native.startDragging).toHaveBeenCalledTimes(1);
  });
});

describe("the window's top edge", () => {
  it("drags once the pointer moves away with the button held", () => {
    const { handlers } = setup("windows");
    handlers.handleTopEdgePointerDown(press({ x: 50, y: 2 }).event);
    window.dispatchEvent(
      Object.assign(new MouseEvent("pointermove", { clientX: 51, clientY: 2, buttons: 1 })),
    );
    expect(native.startDragging).not.toHaveBeenCalled();
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 80, clientY: 2, buttons: 1 }));
    expect(native.startDragging).toHaveBeenCalledTimes(1);
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 120, clientY: 2, buttons: 1 }));
    expect(native.startDragging).toHaveBeenCalledTimes(1);
  });

  it("stops following once the button is up", () => {
    const { handlers } = setup("windows");
    handlers.handleTopEdgePointerDown(press({ x: 50, y: 2 }).event);
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 90, clientY: 2, buttons: 0 }));
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 90, clientY: 2, buttons: 1 }));
    expect(native.startDragging).not.toHaveBeenCalled();
    handlers.handleTopEdgePointerDown(press({ x: 300, y: 2 }).event);
    window.dispatchEvent(new MouseEvent("pointerup"));
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 400, clientY: 2, buttons: 1 }));
    expect(native.startDragging).not.toHaveBeenCalled();
  });

  it("maximizes on a double press in the same spot, by the platform's own way", () => {
    const windows = setup("windows");
    windows.handlers.handleTopEdgePointerDown(press({ x: 50, y: 2 }).event);
    window.dispatchEvent(new MouseEvent("pointerup"));
    const second = press({ x: 52, y: 3 });
    windows.handlers.handleTopEdgePointerDown(second.event);
    expect(second.preventDefault).toHaveBeenCalled();
    expect(windows.maximize).toHaveBeenCalledTimes(1);

    const mac = setup("macos");
    mac.handlers.handleTopEdgePointerDown(press({ x: 50, y: 2 }).event);
    window.dispatchEvent(new MouseEvent("pointerup"));
    mac.handlers.handleTopEdgePointerDown(press({ x: 50, y: 2 }).event);
    expect(mac.pseudo).toHaveBeenCalledTimes(1);
  });

  it("treats presses far apart as separate", () => {
    const { handlers, maximize } = setup("windows");
    handlers.handleTopEdgePointerDown(press({ x: 50, y: 2 }).event);
    window.dispatchEvent(new MouseEvent("pointerup"));
    handlers.handleTopEdgePointerDown(press({ x: 200, y: 2 }).event);
    window.dispatchEvent(new MouseEvent("pointerup"));
    expect(maximize).not.toHaveBeenCalled();
  });

  it("ignores other buttons and the browser", () => {
    const { handlers } = setup("windows");
    handlers.handleTopEdgePointerDown(press({ button: 2 }).event);
    native.tauri = false;
    handlers.handleTopEdgePointerDown(press().event);
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 90, clientY: 90, buttons: 1 }));
    expect(native.startDragging).not.toHaveBeenCalled();
  });
});
