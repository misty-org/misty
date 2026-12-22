import type * as AppZoom from "@/shared/hooks/use_app_zoom";
import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import macosConfig from "../../../src-tauri/tauri.macos.conf.json";
import { App } from "@/desktop/shell/DesktopApp";
import { appZoomRenderScale } from "@/shared/hooks/use_app_zoom";
import { NativeWindowSetup } from "./NativeWindowSetup";
const mocks = vi.hoisted(() => ({
  listen: vi.fn(),
  unlisten: vi.fn(),
  reveal: vi.fn(),
  zoom: vi.fn(),
  platform: vi.fn(),
  background: vi.fn(),
  theme: "#0f0f11",
}));
vi.mock("@/features/settings", () => ({
  settingsBoolean: () => true,
  useSettingsStore: (select: (state: { settings: null }) => unknown) => select({ settings: null }),
  appThemeChangedEvent: "misty://app-theme-changed",
  themeSurfaceColor: () => mocks.theme,
}));
vi.mock("@/native", () => ({
  revealMainWindow: mocks.reveal,
  setWindowSurface: mocks.background,
}));
vi.mock("@/shared/hooks/use_app_zoom", async (importOriginal) => {
  const actual = await importOriginal<typeof AppZoom>();
  return {
    ...actual,
    getAppliedAppZoom: () => 1.4,
    getAppliedAppRenderScale: () => actual.appZoomRenderScale(1.4),
  };
});
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    setZoom: mocks.zoom,
  }),
}));
vi.mock("@/shared/platform/os", () => ({
  platform: mocks.platform,
  browserAvailable: () => true,
}));
vi.mock("@/routing/RouteConfig", async () => {
  const { createMemoryRouter } = await import("react-router-dom");
  return {
    router: createMemoryRouter([{ path: "/", element: <div data-testid="empty-route" /> }]),
  };
});
beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  mocks.platform.mockReturnValue("macos");
  mocks.listen.mockResolvedValue(mocks.unlisten);
  mocks.zoom.mockResolvedValue(undefined);
  mocks.background.mockResolvedValue(undefined);
  mocks.theme = "#0f0f11";
  mocks.reveal.mockResolvedValue(undefined);
  Object.defineProperty(document, "fonts", {
    configurable: true,
    value: {
      ready: Promise.resolve(),
    },
  });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});
describe("main window readiness", () => {
  it("keeps the native macOS window hidden until the positioned reveal", () => {
    expect(macosConfig.app.windows[0].visible).toBe(false);
  });
  it("prepares the window from the app root even before a route renders", async () => {
    const view = render(<App />);
    expect(view.getByTestId("empty-route")).toBeTruthy();
    await act(async () => {
      await vi.runAllTimersAsync();
    });
    expect(mocks.zoom).toHaveBeenCalledWith(appZoomRenderScale(1.4));
    expect(mocks.reveal).toHaveBeenCalledTimes(1);
    expect(mocks.listen).toHaveBeenCalledWith("misty://unsaved-before-quit", expect.any(Function));
    view.unmount();
    await act(async () => {
      await vi.runAllTimersAsync();
    });
    expect(mocks.unlisten).toHaveBeenCalled();
  });
  it("matches the native background on launch and theme changes, then cleans up", async () => {
    const view = render(<NativeWindowSetup />);
    await act(async () => {
      await vi.runAllTimersAsync();
    });
    expect(mocks.background).toHaveBeenLastCalledWith("#0f0f11");
    mocks.theme = "#fafafa";
    await act(async () => {
      window.dispatchEvent(new Event("misty://app-theme-changed"));
      await vi.runAllTimersAsync();
    });
    expect(mocks.background).toHaveBeenLastCalledWith("#fafafa");
    expect(mocks.background.mock.invocationCallOrder[0]).toBeLessThan(
      mocks.reveal.mock.invocationCallOrder[0],
    );
    view.unmount();
    mocks.background.mockClear();
    window.dispatchEvent(new Event("misty://app-theme-changed"));
    expect(mocks.background).not.toHaveBeenCalled();
  });
  it("waits for fonts, saved zoom, and the committed layout before revealing", async () => {
    const onZoom = vi.fn();
    window.addEventListener("misty:app-zoom-changed", onZoom);
    let fontsReady!: () => void;
    let zoomReady!: () => void;
    Object.defineProperty(document, "fonts", {
      configurable: true,
      value: {
        ready: new Promise<void>((resolve) => {
          fontsReady = resolve;
        }),
      },
    });
    mocks.zoom.mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          zoomReady = resolve;
        }),
    );
    render(<NativeWindowSetup />);
    expect(mocks.zoom).not.toHaveBeenCalled();
    expect(mocks.reveal).not.toHaveBeenCalled();
    await act(async () => {
      fontsReady();
    });
    expect(mocks.zoom).toHaveBeenCalledWith(appZoomRenderScale(1.4));
    expect(mocks.reveal).not.toHaveBeenCalled();
    expect(onZoom).not.toHaveBeenCalled();
    await act(async () => {
      zoomReady();
    });
    expect(onZoom).toHaveBeenCalledTimes(1);
    window.removeEventListener("misty:app-zoom-changed", onZoom);
    expect(mocks.reveal).not.toHaveBeenCalled();
    await act(async () => {
      await vi.runAllTimersAsync();
    });
    expect(mocks.reveal).toHaveBeenCalledTimes(1);
  });
  it("does not reveal a screen that unmounted while loading", async () => {
    const view = render(<NativeWindowSetup />);
    view.unmount();
    await act(async () => {
      await vi.runAllTimersAsync();
    });
    expect(mocks.reveal).not.toHaveBeenCalled();
  });
  it("still uses the positioned native reveal if restoring zoom fails", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    mocks.zoom.mockRejectedValueOnce(new Error("zoom failed"));
    render(<NativeWindowSetup />);
    await act(async () => {
      await vi.runAllTimersAsync();
    });
    expect(mocks.reveal).toHaveBeenCalledTimes(1);
  });
  it("leaves other platforms' window visibility alone", async () => {
    mocks.platform.mockReturnValue("ios");
    render(<NativeWindowSetup />);
    await act(async () => {
      await vi.runAllTimersAsync();
    });
    expect(mocks.reveal).not.toHaveBeenCalled();
    expect(mocks.zoom).not.toHaveBeenCalled();
  });
});
