import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  engines: [] as { id: string; name: string }[],
  folder: { folder: "", kind: "scratch" as string },
  home: null as unknown,
  git: null as unknown,
  goal: undefined as unknown,
  live: undefined as unknown,
  usageLimits: vi.fn(),
  gitStatus: vi.fn(),
}));

vi.mock("@/features/agents/engines/engines_api", () => ({
  mistyEngine: "misty",
  useEnginesList: () => ({ data: m.engines }),
}));
vi.mock("@/features/engine-config/usage", () => ({
  usageLimits: m.usageLimits,
  windowLength: (seconds: number) => `${seconds / 3600}h`,
}));
vi.mock("@/features/agents/goals/session_goals", () => ({
  MOST_TURNS: 8,
  useSessionGoals: (select: (s: { goals: Record<string, unknown> }) => unknown) =>
    select({ goals: m.goal ? { c1: m.goal } : {} }),
}));
vi.mock("@/features/agents/conversations/composer/controls/context_usage", () => ({
  useChatContextUsage: () => m.live,
  watchContextUsage: () => () => undefined,
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[], working: false })) };
});
vi.mock("@/features/agents/conversations/view/engine/engine_turn_store", async () => {
  const { create } = await import("zustand");
  return {
    useEngineTurnStore: create(() => ({ byRun: {} as Record<string, unknown> })),
    endedState: (state: string) => state === "done" || state === "failed" || state === "stopped",
  };
});
vi.mock("@/features/agents/personal/AgentSpaceField", () => ({ useAgentHomeSpace: () => m.home }));
vi.mock("@/features/agents/plans/AgentFolderMenu", () => ({
  ChatFolderMenu: () => <span>Shared folders menu</span>,
}));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({ useChatFolder: () => m.folder }));
vi.mock("./ChatFolderPicker", () => ({ ChatFolderPicker: () => <span>Folder picker</span> }));
vi.mock("./git/git_api", () => ({ gitAPI: { status: m.gitStatus } }));
vi.mock("./ThreadLaneRows", () => ({ ThreadLaneRows: () => <span>Thread lane</span> }));
vi.mock("./SessionSections", () => ({
  ContextSources: (props: { branch?: string }) => <span>Sources {props.branch}</span>,
  McpServers: () => null,
  StartCommandRows: () => <span>Start commands</span>,
  TurnStats: () => null,
}));

import { SessionPanel } from "./SessionPanel";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useEngineTurnStore } from "@/features/agents/conversations/view/engine/engine_turn_store";
import { useContextPanel } from "./context_panel_store";

const setChat = (messages: unknown[], extra: Record<string, unknown> = {}) =>
  (useMistyStore as unknown as { setState: (s: object) => void }).setState({
    conversations: [{ id: "c1", messages }],
    working: false,
    ...extra,
  });
const setTurn = (turn: Record<string, unknown>) =>
  (useEngineTurnStore as unknown as { setState: (s: object) => void }).setState({
    byRun: { "run-1": { todos: [], helpers: [], ...turn } },
  });

const agent = (engine = "") =>
  ({ id: "agent-1", name: "Scout", engine, engine_model: "" }) as never;

beforeEach(() => {
  m.engines = [{ id: "claude", name: "Claude Code" }];
  m.folder = { folder: "", kind: "scratch" };
  m.home = null;
  m.goal = undefined;
  m.live = undefined;
  m.usageLimits.mockReset().mockResolvedValue({ providers: [] });
  m.gitStatus.mockReset();
  setChat([]);
  setTurn({});
});
afterEach(cleanup);

describe("SessionPanel", () => {
  it("shows a new Misty chat with nothing sent and the shared-folder menu", () => {
    m.home = { personal: true, space: { name: "Personal" } };
    render(<SessionPanel conversationId="c1" agent={agent()} />);
    expect(screen.getByText("Misty")).toBeTruthy();
    expect(screen.getByText("Nothing sent yet")).toBeTruthy();
    expect(screen.getByText("Personal")).toBeTruthy();
    expect(screen.getByText("Shared folders menu")).toBeTruthy();
    expect(m.usageLimits).not.toHaveBeenCalled();
  });

  it("shows the context used, tokens, cost, cache, effort, helpers and tasks of an outside engine's turn", async () => {
    setChat([
      { role: "user", content: "hi" },
      {
        role: "assistant",
        invocationId: "run-1",
        usage: {
          input: 1000,
          cacheRead: 3000,
          output: 500,
          used: 40000,
          window: 200000,
          costUsd: 0.004,
        },
      },
    ]);
    setTurn({
      model: "claude-opus",
      effort: "xhigh",
      helpers: [{ state: "running" }, { state: "running" }, { state: "done" }],
      todos: Array.from({ length: 8 }, (_, index) => ({
        id: `t${index}`,
        content: `Task ${index}`,
        status: index < 2 ? "complete" : "pending",
      })),
    });
    m.usageLimits.mockResolvedValue({
      providers: [
        {
          id: "claude",
          status: "ok",
          windows: [
            { kind: "weekly", usedPercent: 12.4 },
            { kind: "session", usedPercent: 55, windowSeconds: 18000 },
          ],
        },
      ],
    });
    render(<SessionPanel conversationId="c1" agent={agent("claude")} />);
    expect(screen.getByText("claude-opus")).toBeTruthy();
    expect(screen.getByText("20%")).toBeTruthy();
    expect(screen.getByText(/in, .* out/)).toBeTruthy();
    expect(screen.getByText("<$0.01")).toBeTruthy();
    expect(screen.getByText("75%")).toBeTruthy();
    expect(screen.getByText("Extra high")).toBeTruthy();
    expect(screen.getByText("2 working")).toBeTruthy();
    expect(screen.getByText("2/8")).toBeTruthy();
    expect(screen.getByText("Task 5")).toBeTruthy();
    expect(screen.queryByText("Task 6")).toBeNull();
    expect(screen.getByText("2 more")).toBeTruthy();
    expect(screen.queryByText("Shared folders menu")).toBeNull();
    expect(await screen.findByText("5h usage")).toBeTruthy();
    expect(screen.getByText("Weekly usage")).toBeTruthy();
    expect(m.usageLimits).toHaveBeenCalledWith({ providers: ["claude"], refresh: false });
  });

  it("refreshes the plan's usage on request", async () => {
    m.usageLimits.mockResolvedValue({
      providers: [
        {
          id: "codex",
          status: "ok",
          windows: [{ kind: "session", label: "Daily", usedPercent: 3 }],
        },
      ],
    });
    render(<SessionPanel conversationId="c1" agent={agent("codex")} />);
    expect(await screen.findByText("Daily usage")).toBeTruthy();
    expect(screen.getByText("codex")).toBeTruthy();
    vi.useFakeTimers();
    fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));
    expect(m.usageLimits).toHaveBeenLastCalledWith({ providers: ["codex"], refresh: true });
    await act(async () => vi.advanceTimersByTimeAsync(700));
    vi.useRealTimers();
  });

  it("drops the plan's usage when it can't be read", async () => {
    m.usageLimits.mockRejectedValue(new Error("offline"));
    render(<SessionPanel conversationId="c1" agent={agent("claude")} />);
    await vi.waitFor(() => expect(m.usageLimits).toHaveBeenCalled());
    expect(screen.queryByText(/usage$/)).toBeNull();
  });

  it("shows live context tokens when the reply carries none", () => {
    setChat([{ role: "assistant", invocationId: "run-1" }]);
    m.live = { used: 1200 };
    render(<SessionPanel conversationId="c1" agent={agent()} />);
    expect(screen.getByText("1.2k")).toBeTruthy();
  });

  it("shows the folder's branch, how far it is from its remote and its changes", async () => {
    m.folder = { folder: "/repo", kind: "project" };
    m.home = { personal: false, space: null };
    m.gitStatus.mockResolvedValue({
      branch: "feature",
      ahead: 2,
      behind: 1,
      staged: [{ path: "a", additions: 3, deletions: 1 }],
      unstaged: [],
      untracked: [{ path: "b" }],
    });
    useContextPanel.setState({ tab: null });
    render(<SessionPanel conversationId="c1" agent={agent()} />);
    expect(screen.getByText("No Space")).toBeTruthy();
    expect(screen.getByText("Thread lane")).toBeTruthy();
    expect(screen.getByText("Start commands")).toBeTruthy();
    expect(await screen.findByText("feature")).toBeTruthy();
    expect(screen.getByLabelText("Ahead")).toBeTruthy();
    expect(screen.getByLabelText("Behind")).toBeTruthy();
    expect(screen.getByText("Sources feature")).toBeTruthy();
    fireEvent.click(screen.getByText("2 files changed"));
    expect(useContextPanel.getState().tab).toBe("changes");
  });

  it("shows one changed file and a goal", async () => {
    m.folder = { folder: "/repo", kind: "scratch" };
    m.goal = { text: "Ship the beta", turns: 3 };
    m.gitStatus.mockResolvedValue({
      branch: "",
      ahead: 0,
      behind: 0,
      staged: [],
      unstaged: [{ path: "a" }],
      untracked: [],
    });
    render(<SessionPanel conversationId="c1" agent={agent()} />);
    expect(await screen.findByText("No branch")).toBeTruthy();
    expect(screen.getByText("1 file changed")).toBeTruthy();
    expect(screen.getByText("Ship the beta")).toBeTruthy();
    expect(screen.getByText("3/8")).toBeTruthy();
  });
});
