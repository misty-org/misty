import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

const mocks = vi.hoisted(() => ({
  timeline: vi.fn(),
  steps: vi.fn(),
  openLog: vi.fn(),
}));

vi.mock("./activity_api", () => ({
  activityAPI: { timeline: mocks.timeline, steps: mocks.steps },
}));
vi.mock("./use_run_steps", () => ({
  runStepsKey: (runId: string) => `agents/run-steps:${runId}`,
  useRunEvents: () => undefined,
}));
vi.mock("./RunSteps", () => ({
  RunSteps: (props: {
    runId: string;
    steps: Array<{ title: string }>;
    folder?: string;
    onOpenBrowserLog: (id: string) => void;
  }) => (
    <ol aria-label={`Steps of ${props.runId}`} data-folder={props.folder}>
      {props.steps.map((step) => (
        <li key={step.title}>{step.title}</li>
      ))}
      <button type="button" onClick={() => props.onOpenBrowserLog("call-1")}>
        Browser log
      </button>
    </ol>
  ),
  RunStepsEmpty: ({ children }: { children: string }) => <p>{children}</p>,
}));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  useChatFolder: () => ({ folder: "/w/site" }),
}));
vi.mock("@/features/agents/browser-log/browser_log_store", () => ({
  openBrowserLog: mocks.openLog,
}));
vi.mock("@/features/agents/conversations/state/draft_chat", () => ({
  chatKey: (id: string) => `chat:${id}`,
}));
vi.mock("@/features/agents/personal/AgentAvatar", () => ({
  AgentAvatar: ({ agent }: { agent: { name: string } }) => <span>{`Face of ${agent.name}`}</span>,
}));
vi.mock("@/features/agents/personal/personal_agents_store", async () => {
  const { create } = await import("zustand");
  return { usePersonalAgentsStore: create(() => ({ agents: [{ id: "scout", name: "Scout" }] })) };
});

import { clearCachedResources } from "@/api/cache/cached_resource";
import { StepsPanel } from "./StepsPanel";

const run = (runId: string, over: Record<string, unknown> = {}) => ({
  runId,
  conversationId: "c1",
  engine: "claude",
  mode: "auto",
  state: "completed",
  startedAt: Date.parse("2026-11-30T10:00:00Z"),
  updatedAt: 0,
  tools: 1,
  files: [],
  ...over,
});

const ui = () =>
  render(
    <TooltipProvider>
      <StepsPanel conversationId="c1" />
    </TooltipProvider>,
  );

beforeEach(() => {
  mocks.timeline.mockReset();
  mocks.steps
    .mockReset()
    .mockImplementation(async (runId: string) => [{ title: `Step of ${runId}` }]);
  mocks.openLog.mockClear();
});
afterEach(() => {
  cleanup();
  clearCachedResources();
});

describe("StepsPanel", () => {
  it("says steps will show once the agent works", async () => {
    mocks.timeline.mockResolvedValue([]);
    ui();
    expect(
      await screen.findByText("Each step the agent takes shows here, as it happens."),
    ).toBeTruthy();
    expect(mocks.timeline).toHaveBeenCalledWith(["c1"], 50);
  });

  it("opens the newest run's steps and folds older runs until opened", async () => {
    mocks.timeline.mockResolvedValue([run("r2", { state: "running" }), run("r1")]);
    ui();
    expect(await screen.findByText("Step of r2")).toBeTruthy();
    expect(screen.getByText("Working")).toBeTruthy();
    expect(screen.queryByText("Step of r1")).toBeNull();
    const older = screen.getByRole("button", { expanded: false });
    fireEvent.click(older);
    expect(await screen.findByText("Step of r1")).toBeTruthy();
    expect(screen.getByRole("list", { name: "Steps of r1" }).getAttribute("data-folder")).toBe(
      "/w/site",
    );
    fireEvent.click(screen.getByRole("button", { expanded: true }));
    await waitFor(() => expect(screen.queryByText("Step of r1")).toBeNull());
  });

  it("shows whose run each is when several agents worked in the chat", async () => {
    mocks.timeline.mockResolvedValue([
      run("r2", { agentId: "scout" }),
      run("r1", { agentId: "ghost" }),
    ]);
    ui();
    expect(await screen.findByText("Face of Scout")).toBeTruthy();
    expect(screen.getByText("Face of Agent")).toBeTruthy();
  });

  it("opens the browser log of a step", async () => {
    mocks.timeline.mockResolvedValue([run("r1")]);
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Browser log" }));
    expect(mocks.openLog).toHaveBeenCalledWith("chat:c1", "r1", "call-1");
  });

  it("offers Try again when a run's steps can't be read", async () => {
    mocks.timeline.mockResolvedValue([run("r1")]);
    mocks.steps.mockRejectedValueOnce(new Error("locked"));
    ui();
    expect(await screen.findByText("This run's steps couldn't be read.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Step of r1")).toBeTruthy();
  });

  it("offers Try again when the chat's runs can't be read", async () => {
    mocks.timeline.mockRejectedValueOnce(new Error("locked")).mockResolvedValue([run("r1")]);
    ui();
    expect(await screen.findByText("Couldn't read this chat's steps")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Step of r1")).toBeTruthy();
  });
});
