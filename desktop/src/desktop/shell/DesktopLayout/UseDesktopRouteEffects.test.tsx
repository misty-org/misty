import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter, useLocation, useNavigate } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  activeLayoutView,
  allLayoutViews,
  useSpaceWindowStore,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { configureStartupPreference } from "@/shell";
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

const originalIdentity = useSpaceWindowStore.getState().identity;
beforeEach(() => useWorkspaceStore.getState().reset());
afterEach(() => {
  cleanup();
  localStorage.removeItem("misty:startup-preference:v1");
  useSpaceWindowStore.setState({ identity: originalIdentity });
});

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

  it("opens what moved out of Settings in the Hub", () => {
    const { openSettings, at } = setup("/settings/engines-clis", "/agents?agent=scout");
    expect(openSettings).not.toHaveBeenCalled();
    expect(at()).toBe("/hub?part=agents&at=engines-clis");
  });

  it("sends retired web pages to Work", () => {
    const { at } = setup("/discover");
    expect(at()).toBe("/work");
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

  it("respects explicit pages, mismatched restores and windows without an active Space", () => {
    configureStartupPreference({ reopenLastSession: false });
    useSpaceWindowStore.setState({ identity: { key: "none", spaceId: null } });
    useWorkspaceStore.getState().addSurface(workspaceSurfaceFromRoute("/chats")!);
    expect(setup("/").at()).toBe("/chats");
    cleanup();
    useSpaceWindowStore.setState({ identity: { key: "s1", spaceId: "s1" } });
    useWorkspaceStore.setState({ side: "s2" });
    expect(setup("/").at()).toBe("/chats");
    cleanup();
    useWorkspaceStore.setState({ side: "s1" });
    expect(setup("/spaces/s1/files").at()).toBe("/spaces/s1/files");
    expect(
      allLayoutViews(useWorkspaceStore.getState().layout).some((v) => v.route === "/draft"),
    ).toBe(false);
  });
});
