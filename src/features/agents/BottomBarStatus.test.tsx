import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { AgentBrowserChat, AgentViewStatus } from "./agent-browser/agent_browser_store";
import type { Lesson } from "./tutor/lessons/lesson_types";

const mocks = vi.hoisted(() => ({
  activity: vi.fn(),
  runEvents: [] as Array<() => void>,
  setBrowserExpanded: vi.fn(),
  companionOn: true as boolean | undefined,
  setCompanionOn: vi.fn(),
  folder: { folder: "", kind: "scratch", project: undefined } as {
    folder: string;
    kind: string;
    project?: { name: string; repo: string };
  },
  refresh: vi.fn(),
  runs: null as Array<{ conversationId: string; state: string; startedAt: number }> | null,
  usage: undefined as unknown,
  model: "",
}));

vi.mock("./agents_runtime", () => ({ runtimeAiAPI: { activity: mocks.activity } }));
vi.mock("./runs/local-run/local_run_events", () => ({
  watchAllRunEvents: (listener: () => void) => {
    mocks.runEvents.push(listener);
    return () => undefined;
  },
}));
vi.mock("./activity/use_space_runs", () => ({ useSpaceRuns: () => ({ runs: mocks.runs }) }));
vi.mock("./agent-browser/agent_browser_store", async () => {
  const { create } = await import("zustand");
  return {
    useAgentBrowser: create(() => ({ chats: {} as Record<string, unknown> })),
    setBrowserExpanded: mocks.setBrowserExpanded,
  };
});
vi.mock("./conversations/composer/controls/composer_choices", () => ({
  useChatChoices: () => ({ model: mocks.model }),
}));
vi.mock("./conversations/composer/controls/context_usage", () => ({
  watchContextUsage: vi.fn(),
  useChatContextUsage: () => mocks.usage,
}));
vi.mock("./conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[] })) };
});
vi.mock("./personal/personal_agents_store", async () => {
  const { create } = await import("zustand");
  return {
    usePersonalAgentsStore: create(() => ({
      agents: [
        { id: "misty", name: "Misty", system_managed: true, engine: "claude" },
        { id: "scout", name: "Scout", engine: "codex" },
      ],
    })),
  };
});
vi.mock("./context-panel/git/store", async () => {
  const { create } = await import("zustand");
  return {
    useGitStore: Object.assign(
      create(() => ({ statusByWorkspace: {} as Record<string, unknown> })),
      {},
    ),
  };
});
vi.mock("./context-panel/git/LineCounts", () => ({ LineCounts: () => <span>+3 -1</span> }));
vi.mock("./shared-folders/chat_folder", () => ({ useChatFolder: () => mocks.folder }));
vi.mock("./tutor/cursor/companion_on", () => ({
  useCompanionOn: () => mocks.companionOn,
  setCompanionOn: mocks.setCompanionOn,
}));
vi.mock("./tutor/cursor/companion_state", async () => {
  const { create } = await import("zustand");
  return { useCompanionState: create(() => ({ presentation: { phase: "listening" } })) };
});
vi.mock("./tutor/lessons/lesson_store", async () => {
  const { create } = await import("zustand");
  return { useLessonStore: create(() => ({ lessons: {} as Record<string, unknown> })) };
});
vi.mock("./engines/engines_api", () => ({ mistyEngine: "misty" }));

const { useMistyStore } = await import("./conversations/state/use_misty_store");
const { useAgentBrowser } = await import("./agent-browser/agent_browser_store");
const { useGitStore } = await import("./context-panel/git/store");
const { useLessonStore } = await import("./tutor/lessons/lesson_store");
const { useContextPanel } = await import("./context-panel/context_panel_store");
const {
  AgentBrowsingStatus,
  ApprovalsStatus,
  BranchStatus,
  ChatModelStatus,
  ContextStatus,
  CostStatus,
  FolderStatus,
  RunTimeStatus,
  TutorStatus,
  UnreadStatus,
} = await import("./BottomBarStatus");

const browserChat = (id: string, statuses: AgentViewStatus[]): AgentBrowserChat => ({
  conversationId: id,
  views: statuses.map((status, index) => ({
    id: `${id}-v${index}`,
    label: "",
    taskId: "",
    tabs: [],
    shownScope: "",
    status,
    lastActed: 0,
  })),
  shownView: `${id}-v0`,
  expanded: false,
});

const lesson = (id: string): Lesson => ({
  id,
  title: id,
  objectives: [],
  answerPolicy: "hints",
  hintLevel: "nudge",
  status: "active",
  appliedRuns: [],
  createdAt: "2026-11-30T00:00:00Z",
  updatedAt: "2026-11-30T00:00:00Z",
});

const chat = (id: string, over: Record<string, unknown> = {}) => ({
  id,
  title: id,
  agentId: "",
  messages: [{ id: "m", role: "user", content: "hi" }],
  updatedAt: "2026-11-30T10:00:00Z",
  ...over,
});

const ui = (node: React.ReactNode) => render(<TooltipProvider>{node}</TooltipProvider>);

beforeEach(() => {
  mocks.runEvents.length = 0;
  mocks.activity.mockResolvedValue({ entries: [] });
  mocks.companionOn = true;
  mocks.folder = { folder: "", kind: "scratch" };
  mocks.runs = null;
  mocks.usage = undefined;
  mocks.model = "";
  useMistyStore.setState({ conversations: [] });
  useAgentBrowser.setState({ chats: {} });
  useGitStore.setState({ statusByWorkspace: {}, refresh: mocks.refresh } as never);
  useLessonStore.setState({ lessons: {} });
  useContextPanel.setState({ tab: null, session: false });
});
afterEach(cleanup);

describe("bottom bar statuses", () => {
  it("counts runs waiting for approval and opens the first one's chat", async () => {
    useMistyStore.setState({
      conversations: [chat("c1", { agentId: "scout" }), chat("c2")],
    } as never);
    mocks.activity.mockResolvedValue({
      entries: [
        { conversation_id: "c1", state: "running", updated_at: "1" },
        { conversation_id: "c1", state: "awaiting_approval", updated_at: "2" },
        { conversation_id: "c2", state: "awaiting_approval", updated_at: "1" },
        { conversation_id: "c3", state: "awaiting_approval", updated_at: "1", parent_run_id: "p" },
        { conversation_id: "", state: "awaiting_approval", updated_at: "1" },
      ],
    });
    const open = vi.fn();
    ui(<ApprovalsStatus onOpenChat={open} />);
    fireEvent.click(await screen.findByRole("button", { name: "2 to approve" }));
    expect(open).toHaveBeenCalledWith("scout", "c1");
  });

  it("shows nothing while no run waits, and refreshes after run events", async () => {
    vi.useFakeTimers();
    try {
      ui(<ApprovalsStatus onOpenChat={vi.fn()} />);
      await act(async () => undefined);
      expect(screen.queryByRole("button")).toBeNull();
      mocks.activity.mockResolvedValue({
        entries: [{ conversation_id: "c9", state: "awaiting_approval", updated_at: "1" }],
      });
      act(() => mocks.runEvents.forEach((listener) => listener()));
      await act(async () => vi.advanceTimersByTimeAsync(600));
      expect(screen.getByRole("button", { name: "1 to approve" })).toBeTruthy();
    } finally {
      vi.useRealTimers();
    }
  });

  it("opens the chat whose agent is browsing with its browser widened", () => {
    useAgentBrowser.setState({
      chats: {
        c1: browserChat("c1", ["working"]),
        c2: browserChat("c2", ["done"]),
      },
    });
    const open = vi.fn();
    ui(<AgentBrowsingStatus onOpenChat={open} />);
    fireEvent.click(screen.getByRole("button", { name: "Agent browsing" }));
    expect(mocks.setBrowserExpanded).toHaveBeenCalledWith("c1", true);
    expect(open).toHaveBeenCalledWith("misty", "c1");
    cleanup();
    useAgentBrowser.setState({
      chats: { c1: browserChat("c1", ["working"]), c2: browserChat("c2", ["working"]) },
    });
    ui(<AgentBrowsingStatus onOpenChat={open} />);
    expect(screen.getByRole("button", { name: "2 agents browsing" })).toBeTruthy();
  });

  it("counts unread chats, leaving out lessons and empty chats, and opens the newest", () => {
    useMistyStore.setState({
      conversations: [
        chat("old", { markedUnread: true, updatedAt: "2026-11-29T00:00:00Z" }),
        chat("new", { agentId: "scout", lastReadAt: "2026-11-30T09:00:00Z" }),
        chat("read", { lastReadAt: "2026-11-30T11:00:00Z" }),
        chat("lesson", { markedUnread: true }),
        chat("empty", { markedUnread: true, messages: [] }),
      ],
    } as never);
    useLessonStore.setState({ lessons: { lesson: lesson("lesson") } });
    const open = vi.fn();
    ui(<UnreadStatus onOpenChat={open} />);
    fireEvent.click(screen.getByRole("button", { name: "2 unread" }));
    expect(open).toHaveBeenCalledWith("scout", "new");
  });

  it("names what the tutor is doing and turns it off", () => {
    ui(<TutorStatus />);
    fireEvent.click(screen.getByRole("button", { name: "Cursor listening" }));
    expect(mocks.setCompanionOn).toHaveBeenCalledWith(false);
    cleanup();
    mocks.companionOn = false;
    ui(<TutorStatus />);
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("shows the chat's model, or the default", () => {
    useMistyStore.setState({ conversations: [chat("c1", { agentId: "scout" })] } as never);
    ui(<ChatModelStatus conversationId="c1" />);
    expect(screen.getByText("Default model")).toBeTruthy();
    cleanup();
    mocks.model = "gpt-5";
    ui(<ChatModelStatus conversationId="c1" />);
    expect(screen.getByText("gpt-5")).toBeTruthy();
    cleanup();
    useMistyStore.setState({ conversations: [chat("c1", { agentId: "gone" })] } as never);
    ui(<ChatModelStatus conversationId="c1" />);
    expect(screen.queryByText("gpt-5")).toBeNull();
  });

  it("shows how full the context is and opens the session card", () => {
    useMistyStore.setState({
      conversations: [
        chat("c1", { messages: [{ id: "m", role: "assistant", invocationId: "r1" }] }),
      ],
    } as never);
    mocks.usage = { input_tokens: 500, output_tokens: 0, context_window: 1000 };
    ui(<ContextStatus conversationId="c1" />);
    fireEvent.click(screen.getByRole("button", { name: "50%" }));
    expect(useContextPanel.getState().session).toBe(true);
    cleanup();
    mocks.usage = undefined;
    ui(<ContextStatus conversationId="c1" />);
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("adds up the chat's cost and opens the session card", () => {
    useMistyStore.setState({
      conversations: [
        chat("c1", {
          messages: [
            { id: "a", role: "assistant", usage: { input: 10, output: 5, costUsd: 0.5 } },
            { id: "b", role: "assistant", usage: { input: 10, output: 5, costUsd: 0.25 } },
          ],
        }),
        chat("c2", {
          messages: [
            { id: "a", role: "assistant", usage: { input: 1, output: 1, costUsd: 0.001 } },
          ],
        }),
      ],
    } as never);
    ui(<CostStatus conversationId="c1" />);
    fireEvent.click(screen.getByRole("button", { name: "$0.75" }));
    expect(useContextPanel.getState().session).toBe(true);
    cleanup();
    ui(<CostStatus conversationId="c2" />);
    expect(screen.getByRole("button", { name: "<$0.01" })).toBeTruthy();
    cleanup();
    ui(<CostStatus conversationId="none" />);
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("names the chat's folder by its kind and opens Files", () => {
    ui(<FolderStatus conversationId="c1" />);
    expect(screen.queryByRole("button")).toBeNull();
    cleanup();
    mocks.folder = { folder: "/data/scratch/c1", kind: "scratch" };
    ui(<FolderStatus conversationId="c1" />);
    fireEvent.click(screen.getByRole("button", { name: "Scratch" }));
    expect(useContextPanel.getState().tab).toBe("files");
    cleanup();
    mocks.folder = { folder: "/w/web", kind: "repo", project: { name: "", repo: "acme/web-app" } };
    ui(<FolderStatus conversationId="c1" />);
    expect(screen.getByRole("button", { name: "web-app" })).toBeTruthy();
    cleanup();
    mocks.folder = { folder: "/Users/ana/code/site/", kind: "local" };
    ui(<FolderStatus conversationId="c1" />);
    expect(screen.getByRole("button", { name: "site" })).toBeTruthy();
  });

  it("shows the folder's branch with its line counts and opens Changes", () => {
    mocks.folder = { folder: "/w/web", kind: "local" };
    ui(<BranchStatus conversationId="c1" />);
    expect(mocks.refresh).toHaveBeenCalledWith("/w/web");
    expect(screen.queryByRole("button")).toBeNull();
    act(() =>
      useGitStore.setState({
        statusByWorkspace: {
          "/w/web": { branch: "main", staged: [], unstaged: [], untracked: [] },
        },
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: /main/ }));
    expect(screen.getByText("+3 -1")).toBeTruthy();
    expect(useContextPanel.getState().tab).toBe("changes");
  });

  it("counts the running run's time", () => {
    vi.useFakeTimers();
    try {
      vi.setSystemTime(new Date("2026-11-30T10:00:00Z"));
      mocks.runs = [{ conversationId: "c1", state: "running", startedAt: Date.now() - 65_000 }];
      ui(<RunTimeStatus conversationId="c1" />);
      expect(screen.getByText("1m 5s")).toBeTruthy();
      act(() => vi.advanceTimersByTime(1000));
      expect(screen.getByText("1m 6s")).toBeTruthy();
      cleanup();
      mocks.runs = [{ conversationId: "c1", state: "running", startedAt: Date.now() - 5_000 }];
      ui(<RunTimeStatus conversationId="c1" />);
      expect(screen.getByText("5s")).toBeTruthy();
      cleanup();
      ui(<RunTimeStatus conversationId="c2" />);
      expect(screen.queryByText(/s$/)).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });
});
