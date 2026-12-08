import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter, useLocation, useNavigate } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { activeLayoutView, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import { useDesktopRouteEffects } from "./use_desktop_route_effects";

function Host({ previous, openSettings }: { previous: string; openSettings: () => void }) {
  const location = useLocation();
  const navigate = useNavigate();
  useDesktopRouteEffects({
    location,
    navigate,
    lastAppRoute: "/agents?agent=remembered",
    lastNonSettingsRouteRef: { current: previous },
    openSettingsOverlay: openSettings,
  });
  return <output data-testid="at">{`${location.pathname}${location.search}`}</output>;
}

function setup(start: string, previous = "") {
  const openSettings = vi.fn();
  render(
    <MemoryRouter initialEntries={[start]}>
      <Host previous={previous} openSettings={openSettings} />
    </MemoryRouter>,
  );
  return { openSettings, at: () => screen.getByTestId("at").textContent };
}

beforeEach(() => useWorkspaceStore.getState().reset());
afterEach(cleanup);

describe("desktop routes", () => {
  it("opens Settings over the page the person was on", () => {
    const { openSettings, at } = setup("/settings/general", "/agents?agent=scout");
    expect(openSettings).toHaveBeenCalledTimes(1);
    expect(at()).toBe("/agents?agent=scout");
  });

  it("falls back to the last app page when the previous one was Settings", () => {
    const { at } = setup("/settings", "/settings/voice");
    expect(at()).toBe("/agents?agent=remembered");
  });

  it("sends retired web pages to Agents", () => {
    const { at } = setup("/discover");
    expect(at()).toBe("/agents");
  });

  it("opens a route's surface as the active tab", () => {
    setup("/spaces/s1/files");
    expect(activeLayoutView(useWorkspaceStore.getState().layout)?.route).toBe("/spaces/s1/files");
  });

  it("focuses the new-tab placeholder that is already open", () => {
    useWorkspaceStore.getState().newTab();
    const { at } = setup("/new");
    expect(activeLayoutView(useWorkspaceStore.getState().layout)?.placeholder).toBe(true);
    expect(at()).toBe("/new");
  });

  it("goes from the root to the open tab", () => {
    useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute("/spaces/s1/files")!);
    const { at } = setup("/");
    expect(at()).toBe("/spaces/s1/files");
  });
});
