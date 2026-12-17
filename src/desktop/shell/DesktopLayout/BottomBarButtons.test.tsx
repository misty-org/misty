import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";

const host = vi.hoisted(() => ({
  panelOpen: false,
  togglePanel: vi.fn(),
  theme: "dark",
  updateSetting: vi.fn(),
  openSettings: vi.fn(),
  zoom: 1,
  setZoom: vi.fn(),
  opened: [] as string[],
}));

vi.mock("@/features/app-windows", () => ({
  useWindowDockingLayout: () => ({ tabs: "right" }),
}));
vi.mock("@/features/agents", () => ({
  useMistyPanelStore: Object.assign(
    (select: (state: { chatOpen: boolean }) => unknown) => select({ chatOpen: host.panelOpen }),
    { getState: () => ({ toggle: host.togglePanel }) },
  ),
  readDeviceState: async () => null,
  updateDeviceState: async () => undefined,
}));
vi.mock("@/features/settings", () => ({
  openSettings: host.openSettings,
  useAppThemeStore: (select: (state: { resolvedTheme: string }) => unknown) =>
    select({ resolvedTheme: host.theme }),
  useSettingsStore: { getState: () => ({ updateSetting: host.updateSetting }) },
}));
vi.mock("@/shared/hooks/use_app_zoom", () => ({
  appZoomDefault: 1,
  setAppZoom: host.setZoom,
  useAppZoomValue: () => host.zoom,
}));
vi.mock("./space_navigation", () => ({
  openNewTab: () => host.opened.push("tab"),
}));

const buttons = await import("./BottomBarButtons");
const { useSearchDialog } = await import("./search/search_store");

function show(node: ReactNode) {
  return render(<TooltipProvider>{node}</TooltipProvider>);
}

const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

beforeEach(() => {
  host.panelOpen = false;
  host.theme = "dark";
  host.zoom = 1;
  host.opened.length = 0;
  for (const fn of [host.togglePanel, host.updateSetting, host.openSettings, host.setZoom])
    fn.mockClear();
  useSidebarCollapsedStore.setState({ collapsed: false });
});
afterEach(cleanup);

describe("the window bar's buttons", () => {
  it("shows the zoom only while it isn't 100%, and resets it", () => {
    const { container } = show(<buttons.ZoomLevel />);
    expect(container.textContent).toBe("");
    cleanup();
    host.zoom = 1.25;
    show(<buttons.ZoomLevel />);
    press("125%");
    expect(host.setZoom).toHaveBeenCalledWith(1);
  });

  it("opens the shortcuts, a new tab and search", () => {
    show(
      <>
        <buttons.ShortcutsButton />
        <buttons.NewTabButton />
        <buttons.SearchButton />
      </>,
    );
    press("Shortcuts");
    expect(host.openSettings).toHaveBeenCalledWith("shortcuts");
    press("New tab");
    expect(host.opened).toEqual(["tab"]);
    press("Search");
    expect(useSearchDialog.getState().open).toBe(true);
  });

  it("shows or hides the Misty panel", () => {
    show(<buttons.MistyPanelButton />);
    press("Show the Misty panel");
    expect(host.togglePanel).toHaveBeenCalled();
    cleanup();
    host.panelOpen = true;
    show(<buttons.MistyPanelButton />);
    expect(screen.getByRole("button", { name: "Hide the Misty panel" })).toBeTruthy();
  });

  it.each(["left", "right"] as const)("points toward the next action on the %s", (side) => {
    show(<buttons.SidebarButton side={side} />);
    const button = screen.getByRole("button", { name: "Hide the sidebar" });
    expect(button.querySelector(`.lucide-panel-${side}-close`)).toBeTruthy();
    act(() => press("Hide the sidebar"));
    expect(useSidebarCollapsedStore.getState().collapsed).toBe(true);
    expect(screen.getByRole("button", { name: "Show the sidebar" })).toBe(button);
    expect(button.querySelector(`.lucide-panel-${side}-open`)).toBeTruthy();
  });

  it("uses the window docking side in the bottom bar", () => {
    show(<buttons.SidebarButton />);
    expect(screen.getByRole("button").querySelector(".lucide-panel-right-close")).toBeTruthy();
  });

  it("switches the theme to the other one", () => {
    show(<buttons.ThemeButton />);
    press("Switch to the light theme");
    expect(host.updateSetting).toHaveBeenCalledWith("appearance", "theme_mode", "light");
    cleanup();
    host.theme = "light";
    show(<buttons.ThemeButton />);
    press("Switch to the dark theme");
    expect(host.updateSetting).toHaveBeenLastCalledWith("appearance", "theme_mode", "dark");
  });
});
