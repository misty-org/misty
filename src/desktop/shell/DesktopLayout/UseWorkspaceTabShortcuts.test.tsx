import { act, cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invokeShortcutCommand } from "@/features/shortcuts";
import { allLayoutViews, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

vi.mock("@/features/agents", () => ({
  usePersonalAgentsStore: {
    getState: () => ({
      agents: [{ id: "coder", enabled: true, engine: "claude" }],
      selected: { global: "" },
    }),
  },
  defaultAgentOf: () => undefined,
}));

const { useWorkspaceTabShortcuts } = await import("./use_workspace_tab_shortcuts");

function Host({ onClosed }: { onClosed: () => void }) {
  useWorkspaceTabShortcuts(onClosed);
  const location = useLocation();
  return <output data-testid="at">{`${location.pathname}${location.search}`}</output>;
}

function setup(start = "/spaces/s1/files") {
  const onClosed = vi.fn();
  render(
    <MemoryRouter initialEntries={[start]}>
      <Host onClosed={onClosed} />
    </MemoryRouter>,
  );
  return { onClosed, at: () => screen.getByTestId("at").textContent };
}

function open(route: string) {
  return useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute(route)!);
}

beforeEach(() => useWorkspaceStore.getState().reset());
afterEach(cleanup);

describe("tab shortcuts", () => {
  it("opens a new tab and goes to it", () => {
    const { at } = setup();
    const before = allLayoutViews(useWorkspaceStore.getState().layout).length;
    act(() => void invokeShortcutCommand("workspace.new_tab"));
    const views = allLayoutViews(useWorkspaceStore.getState().layout);
    expect(views).toHaveLength(before + 1);
    expect(at()).toBe(views.at(-1)?.route);
  });

  it("steps through tabs and jumps to one by number", () => {
    open("/spaces/s1/files");
    open("/agents?agent=coder");
    const { at } = setup("/agents?agent=coder");
    act(() => void invokeShortcutCommand("workspace.tab_1"));
    const first = at();
    act(() => void invokeShortcutCommand("workspace.tab_9"));
    const last = at();
    expect(first).not.toBe(last);
    act(() => void invokeShortcutCommand("workspace.previous_tab"));
    expect(at()).toBe(first);
    act(() => void invokeShortcutCommand("workspace.next_tab"));
    expect(at()).toBe(last);
  });

  it("closes the open tab and reopens it", () => {
    open("/spaces/s1/files");
    open("/agents?agent=coder");
    const { onClosed, at } = setup("/agents?agent=coder");
    const before = allLayoutViews(useWorkspaceStore.getState().layout).length;
    act(() => void invokeShortcutCommand("workspace.close_tab"));
    expect(onClosed).toHaveBeenCalled();
    act(() => void invokeShortcutCommand("workspace.reopen_tab"));
    expect(at()).toBe("/agents?agent=coder");
    expect(allLayoutViews(useWorkspaceStore.getState().layout).length).toBe(before);
  });

  it("focuses a tab another part of the app asks for", () => {
    const friends = open("/spaces/s1/files");
    open("/agents?agent=coder");
    const { at } = setup("/agents?agent=coder");
    act(() => {
      window.dispatchEvent(new CustomEvent("misty:focus-workspace-tab", { detail: {} }));
      window.dispatchEvent(
        new CustomEvent("misty:focus-workspace-tab", { detail: { tabId: "missing" } }),
      );
    });
    expect(at()).toBe("/agents?agent=coder");
    act(() => {
      window.dispatchEvent(
        new CustomEvent("misty:focus-workspace-tab", { detail: { tabId: friends.id } }),
      );
    });
    expect(at()).toBe("/spaces/s1/files");
  });
});
