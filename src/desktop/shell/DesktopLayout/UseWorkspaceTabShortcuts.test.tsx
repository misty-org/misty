import { act, cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invokeShortcutCommand } from "@/features/shortcuts";
import { allLayoutViews, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

vi.mock("@/features/agents", () => ({
  useThreadStore: {
    getState: () => ({
      channels: {
        verified: {
          place: { spaceId: "s1", channelId: "verified", agentId: "coder" },
          threads: [{ id: "known" }],
        },
        elsewhere: {
          place: { spaceId: "s2", channelId: "elsewhere", agentId: "coder" },
          threads: [],
        },
      },
    }),
  },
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

it("wraps within matching tab types and returns to the previously focused tab", () => {
  const state = useWorkspaceStore.getState();
  const first = state.addSurface({
    ...workspaceSurfaceFromRoute("/home/workbench?workspace=alpha")!,
    forceNew: true,
  });
  const other = state.addSurface({
    ...workspaceSurfaceFromRoute("/home/workbench?simulator=alpha")!,
    forceNew: true,
  });
  const last = state.addSurface({
    ...workspaceSurfaceFromRoute("/home/workbench?workspace=beta")!,
    forceNew: true,
  });
  const { at } = setup(last.route);
  act(() => void invokeShortcutCommand("workspace.next_same_type"));
  expect(at()).toBe(first.route);
  act(() => void invokeShortcutCommand("workspace.previous_same_type"));
  expect(at()).toBe(last.route);
  act(() => void invokeShortcutCommand("workspace.recent_tab"));
  expect(at()).toBe(first.route);
  act(() => void state.focusView(other.id));
  expect(invokeShortcutCommand("workspace.next_same_type")).toBe(false);
});

it("moves an active tab without leaving or splitting a group", () => {
  const state = useWorkspaceStore.getState();
  const add = (id: string) =>
    state.addSurface({
      ...workspaceSurfaceFromRoute("/home/workbench?workspace=" + id)!,
      forceNew: true,
    });
  add("before");
  add("one");
  const two = add("two");
  const id = () => useWorkspaceStore.getState().layout.activeTabId!;
  const order = () => useWorkspaceStore.getState().layout.tabs!.map((tab) => tab.id);
  const { at } = setup(two.route);
  const original = order();
  const second = id();
  const first = original.at(-2)!;
  act(() => state.groupTabWith(second, first));
  const before = order();
  const was = before.indexOf(second);
  const direction = was > before.indexOf(first) ? "left" : "right";
  act(() => {
    expect(invokeShortcutCommand("workspace.move_tab_" + direction)).toBe(true);
  });
  expect(id()).toBe(second);
  expect(order().indexOf(first)).toBe(was);
  expect(invokeShortcutCommand("workspace.move_tab_" + direction)).toBe(false);
  expect(at()).toBe(two.route);
});

it("cycles exact terminal and agent tabs only, skipping unknown or human conversations", () => {
  const store = useWorkspaceStore.getState();
  const add = (route: string) =>
    store.addSurface({ ...workspaceSurfaceFromRoute(route)!, forceNew: true });
  const terminal = add("/spaces/s1/terminal");
  add("/spaces/s1/chat?conversation=human");
  add("/spaces/s1/chat?conversation=elsewhere");
  add("/spaces/s1/chat?conversation=verified&thread=absent");
  add("/spaces/s1/workbench?simulator=one");
  const chat = add("/spaces/s1/chat?conversation=verified&thread=known");
  add("/agents?view=tasks");
  const native = add("/agents?agent=coder");
  const file = add("/spaces/s1/files");
  const { at } = setup(file.route);
  const cycle = (direction: "next" | "previous") =>
    act(() => {
      expect(invokeShortcutCommand("workspace." + direction + "_terminal_tab")).toBe(true);
    });
  cycle("next");
  expect(at()).toBe(terminal.route);
  cycle("next");
  expect(at()).toBe(chat.route);
  cycle("next");
  expect(at()).toBe(native.route);
  cycle("next");
  expect(at()).toBe(terminal.route);
  cycle("previous");
  expect(at()).toBe(native.route);
  act(() => {
    store.focusView(file.id);
  });
  cycle("previous");
  expect(at()).toBe(native.route);
});

it("skips collapsed groups and leaves a lone active terminal alone", () => {
  const store = useWorkspaceStore.getState();
  open("/agents?agent=coder");
  const id = useWorkspaceStore.getState().layout.activeTabId!;
  store.newTabGroup(id);
  const group = useWorkspaceStore.getState().layout.groups![0].id;
  const terminal = open("/home/terminal");
  store.updateTabGroup(group, { collapsed: true });
  const { at } = setup(terminal.route);
  expect(invokeShortcutCommand("workspace.next_terminal_tab")).toBe(false);
  expect(at()).toBe(terminal.route);
});
