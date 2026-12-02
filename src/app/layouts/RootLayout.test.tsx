import { act, cleanup, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invokeShortcutCommand } from "@/features/shortcuts";

const host = vi.hoisted(() => ({
  tauri: false,
  loadSystem: vi.fn(async () => undefined),
  install: vi.fn(
    (..._args: unknown[]) =>
      () =>
        undefined,
  ),
  zoom: {
    zoomIn: vi.fn(),
    zoomOut: vi.fn(),
    resetZoom: vi.fn(),
    indicatorVisible: false,
    zoomPercent: 100,
  },
}));

vi.mock("@/features/account", () => ({
  AuthProvider: ({ children }: { children: ReactNode }) => <>{children}</>,
  useAuth: () => ({ outletKey: "account-1" }),
  useNativeSessionStore: (select: (state: { loadSystem: () => Promise<void> }) => unknown) =>
    select({ loadSystem: host.loadSystem }),
  DevicePreferencesBridge: () => null,
}));
vi.mock("@/features/settings", () => ({ useDocumentAppAppearance: () => undefined }));
vi.mock("@/app/ShortcutRuntime", () => ({ ShortcutRuntime: () => null }));
vi.mock("@/features/pets", () => ({ PetRuntime: () => null }));
vi.mock("@/features/agents", () => ({ RunNotifier: () => null }));
vi.mock("@/features/app-windows", () => ({ TrayVisibility: () => null }));
vi.mock("@/features/spaces/file-pick", () => ({ FilePickHost: () => null }));
vi.mock("@/shared/hooks/use_app_zoom", () => ({ useAppZoom: () => host.zoom }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.tauri }));
vi.mock("@/shared/platform/os", () => ({ platform: () => "macos" }));
vi.mock("@/app/routing/deep_links", () => ({ installMistyDeepLinkHandler: host.install }));

const { RootLayout } = await import("./RootLayout");

const allowed = () => true;
const authRoute = () => "/signin";

function show() {
  return render(
    <MemoryRouter>
      <Routes>
        <Route
          element={
            <RootLayout isDeepLinkRouteAllowed={allowed} resolveAuthDeepLinkRoute={authRoute} />
          }
        >
          <Route index element={<span>Home page</span>} />
        </Route>
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  host.tauri = false;
  host.loadSystem.mockClear();
  host.install.mockClear();
  host.zoom.indicatorVisible = false;
  host.zoom.zoomPercent = 100;
  delete document.documentElement.dataset.osPlatform;
});
afterEach(cleanup);

describe("the root layout", () => {
  it("shows the page and listens for Misty's links", () => {
    show();
    expect(screen.getByText("Home page")).toBeTruthy();
    expect(host.install).toHaveBeenCalledWith(expect.any(Function), allowed, authRoute);
    expect(host.loadSystem).not.toHaveBeenCalled();
  });

  it("zooms with the zoom shortcuts and shows the level while it changes", () => {
    host.zoom.indicatorVisible = true;
    host.zoom.zoomPercent = 120;
    show();
    act(() => {
      invokeShortcutCommand("app.zoom_in");
      invokeShortcutCommand("app.zoom_out");
      invokeShortcutCommand("app.zoom_reset");
    });
    expect(host.zoom.zoomIn).toHaveBeenCalled();
    expect(host.zoom.zoomOut).toHaveBeenCalled();
    expect(host.zoom.resetZoom).toHaveBeenCalled();
    expect(screen.getByRole("status").textContent).toBe("120%");
  });

  it("loads the system session once and marks the platform in the desktop app", () => {
    host.tauri = true;
    show();
    expect(host.loadSystem).toHaveBeenCalledTimes(1);
    expect(document.documentElement.dataset.osPlatform).toBe("macos");
  });
});
