import { beforeEach, describe, expect, it, vi } from "vitest";
import { dockLeaves } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const agentsState = vi.hoisted(() => ({
  agents: [] as { id: string; enabled: boolean; engine?: string; system_managed?: boolean }[],
  selected: { global: "" },
  fallback: undefined as { id: string } | undefined,
}));

vi.mock("@/features/agents", () => ({
  usePersonalAgentsStore: { getState: () => agentsState },
  defaultAgentOf: () => agentsState.fallback,
}));

const {
  agentChatRoute,
  agentSharedThreadRoute,
  newChatRoute,
  openChatRoute,
  openNewChat,
  openNewTab,
  openWorkspaceRoute,
  openWorkspaceRouteAt,
  openWorkspaceRouteIn,
} = await import("./space_navigation");

const query = (route: string) => new URL(route, "https://misty.local").searchParams;
const panes = () => dockLeaves(useWorkspaceStore.getState().layout.root);

beforeEach(() => {
  useWorkspaceStore.getState().reset();
  agentsState.agents = [];
  agentsState.selected = { global: "" };
  agentsState.fallback = undefined;
});

describe("chat routes", () => {
  it("names the agent, the chat and a fresh start", () => {
    expect(openChatRoute("scout", "c1")).toBe("/agents?agent=scout&conversation=c1");
    expect(agentChatRoute("scout")).toBe("/agents?agent=scout");
    expect(query(agentChatRoute("scout", undefined, true)).get("new")).toMatch(/^\d+$/);
    expect(agentSharedThreadRoute("scout", "t1")).toBe("/agents?agent=scout&thread=t1");
  });

  it("starts a new chat with the picked agent, else one with an engine, else the default", () => {
    agentsState.agents = [
      { id: "sys", enabled: true, system_managed: true },
      { id: "plain", enabled: true },
      { id: "coder", enabled: true, engine: "claude" },
    ];
    agentsState.selected = { global: "sys" };
    expect(query(newChatRoute()).get("agent")).toBe("coder");
    agentsState.selected = { global: "plain" };
    expect(query(newChatRoute()).get("agent")).toBe("plain");
    agentsState.agents = [{ id: "idle", enabled: false }];
    agentsState.fallback = { id: "fallback" };
    expect(query(newChatRoute()).get("agent")).toBe("fallback");
    agentsState.fallback = undefined;
    expect(query(newChatRoute()).get("agent")).toBe("idle");
    agentsState.agents = [];
    expect(newChatRoute()).toBe("/agents");
  });
});

describe("opening routes in the workspace", () => {
  it("opens a route's surface and hands back its view on that route", () => {
    const onOpen = vi.fn();
    openWorkspaceRoute("/agents?agent=scout", onOpen);
    expect(onOpen.mock.calls[0]![0]).toMatchObject({
      surfaceId: "agents",
      route: "/agents?agent=scout",
    });
    openWorkspaceRoute("/settings", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("opens a route as a tab or beside the focused pane", () => {
    const onOpen = vi.fn();
    openWorkspaceRouteIn("/friends", "tab", onOpen);
    expect(panes()).toHaveLength(1);
    openWorkspaceRouteIn("/agents?agent=a", "right", onOpen);
    expect(panes().length).toBeGreaterThan(1);
    expect(onOpen.mock.calls[1]![0].route).toBe("/agents?agent=a");
    openWorkspaceRouteIn("/welcome", "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
  });

  it("opens a route split against a given pane", () => {
    const onOpen = vi.fn();
    openWorkspaceRouteIn("/friends", "tab", onOpen);
    const paneId = useWorkspaceStore.getState().layout.focusedPaneId;
    openWorkspaceRouteAt("/agents?agent=a", paneId, "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
    expect(panes().length).toBeGreaterThan(1);
    openWorkspaceRouteAt("/signin", paneId, "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
  });

  it("opens a new chat, and a new tab with it", () => {
    agentsState.agents = [{ id: "coder", enabled: true, engine: "claude" }];
    const onOpen = vi.fn();
    openNewChat(onOpen);
    expect(query(onOpen.mock.calls[0]![0].route).get("agent")).toBe("coder");
    openNewTab(onOpen);
    expect(query(onOpen.mock.calls[1]![0].route).get("agent")).toBe("coder");
    agentsState.agents = [];
    openNewTab(onOpen);
    expect(onOpen).toHaveBeenCalledTimes(3);
  });
});
