import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type { GlobalAiContextRef } from "@/features/agents/conversations/state/conversation_types";
import type { Execution } from "@/features/agents/runs/local-execution/local_execution_state";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async () => undefined),
  pause: vi.fn(async () => undefined),
  continueQueued: vi.fn(async () => undefined),
  listeners: new Map<string, (event: { payload: { id: string } }) => void>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    listen: async (name: string, handler: (event: { payload: { id: string } }) => void) => {
      mocks.listeners.set(name, handler);
      return () => mocks.listeners.delete(name);
    },
  }),
}));
vi.mock("@/features/agents/runs/local-execution/local_execution_state", async () => {
  const { create } = await import("zustand");
  return {
    useLocalExecution: create(() => ({ execution: null as unknown })),
    pauseLocalExecution: mocks.pause,
  };
});
vi.mock("@/features/agents/runs/local-execution/local_execution_followups", () => ({
  continueQueuedLocalWork: mocks.continueQueued,
}));
vi.mock("@/features/agents/personal/personal_agents_store", async () => {
  const { create } = await import("zustand");
  return { usePersonalAgentsStore: create(() => ({ agents: [{ id: "a1", name: "Scout" }] })) };
});
vi.mock("./AgentControlIsland", () => ({ AgentControlIsland: () => <p>Control island</p> }));
vi.mock("@/features/agents/artifacts/TaskArtifactList", () => ({ TaskArtifacts: () => null }));

const { useLocalExecution } =
  await import("@/features/agents/runs/local-execution/local_execution_state");
const { AgentExecutionSurface } = await import("./AgentExecutionSurface");

const page = (id: string, title: string): GlobalAiContextRef => ({
  id,
  kind: "page",
  title,
  source: "local",
});

const execution = (over: Partial<Execution> = {}): Execution => ({
  taskId: "t1",
  accountId: "acc",
  agentId: "a1",
  spaceId: "s1",
  state: "running",
  views: ["v1", "v2"],
  context: [
    page("v1", "Shop"),
    page("v2", "Cart"),
  ],
  deviceContexts: [],
  ...over,
});

const ui = () =>
  render(
    <TooltipProvider>
      <AgentExecutionSurface />
      <NoticeViewport />
    </TooltipProvider>,
  );

beforeEach(() => {
  mocks.invoke.mockReset().mockResolvedValue(undefined);
  mocks.pause.mockClear();
  mocks.continueQueued.mockReset().mockResolvedValue(undefined);
  mocks.listeners.clear();
  useLocalExecution.setState({ execution: null });
});
afterEach(cleanup);

describe("AgentExecutionSurface", () => {
  it("shows only the control island while nothing runs here or autopilot drives", () => {
    ui();
    expect(screen.getByText("Control island")).toBeTruthy();
    expect(screen.queryByRole("region")).toBeNull();
    cleanup();
    useLocalExecution.setState({ execution: execution({ autopilot: true }) });
    ui();
    expect(screen.queryByRole("region")).toBeNull();
  });

  it("puts the active tab's page in the workspace and locks it while the agent works", async () => {
    useLocalExecution.setState({ execution: execution() });
    ui();
    expect(screen.getByRole("region", { name: "Scout workspace" })).toBeTruthy();
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("browser_agent_set_locked", {
        request: { id: "v1" },
        locked: true,
        agent: "a1",
      }),
    );
    expect(mocks.invoke).toHaveBeenCalledWith("browser_webviews_hide_all");
    expect(mocks.invoke).toHaveBeenCalledWith("browser_webview_show", { request: { id: "v1" } });
    fireEvent.click(screen.getByRole("button", { name: "Cart" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("browser_webview_show", { request: { id: "v2" } }),
    );
    expect(screen.getByRole("button", { name: "Cart" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("follows the tab the agent moves to", async () => {
    useLocalExecution.setState({ execution: execution() });
    ui();
    await waitFor(() => expect(mocks.listeners.has("misty://agent-target")).toBe(true));
    act(() => mocks.listeners.get("misty://agent-target")!({ payload: { id: "v2" } }));
    expect(screen.getByRole("button", { name: "Cart" }).getAttribute("aria-pressed")).toBe("true");
    act(() => mocks.listeners.get("misty://agent-target")!({ payload: { id: "other" } }));
    expect(screen.getByRole("button", { name: "Cart" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("says when native apps are the work, with no pages", () => {
    useLocalExecution.setState({
      execution: execution({ views: [], context: [], agentId: "ghost" }),
    });
    ui();
    expect(screen.getByRole("region", { name: "Agent workspace" })).toBeTruthy();
    expect(
      screen.getByText("Working with native apps. Progress and results appear in chat."),
    ).toBeTruthy();
  });

  it("carries on with queued work once a task finishes, saying when it can't", async () => {
    mocks.continueQueued.mockRejectedValue("No default engine is set.");
    useLocalExecution.setState({ execution: execution({ state: "finished" }) });
    ui();
    expect(mocks.continueQueued).toHaveBeenCalledWith("t1");
    expect(await screen.findByText("No default engine is set.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open engine settings" })).toBeTruthy();
  });

  it("says when the page can't be placed", async () => {
    mocks.invoke.mockRejectedValueOnce("webview gone");
    useLocalExecution.setState({ execution: execution() });
    ui();
    expect(await screen.findByText("webview gone")).toBeTruthy();
  });

  it("pauses the task when the window goes away", () => {
    useLocalExecution.setState({ execution: execution() });
    ui();
    window.dispatchEvent(new Event("pagehide"));
    expect(mocks.pause).toHaveBeenCalled();
  });
});
