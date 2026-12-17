import { useSideThread } from "@/features/agents/conversations/view/side_thread";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SideChatAccess } from "@/features/agents/conversations/view/side_chat_drafts";
import TasksPane from "./TasksPane";

const host = vi.hoisted(() => ({
  profile: { id: "local" },
  windowId: "window",
  identity: { spaceId: "space" },
  local: { accountId: "me", conversations: [] },
  shown: true,
  session: 1,
  store: {} as Record<string, unknown>,
  inspect: vi.fn(),
  read: vi.fn(),
  invoke: vi.fn(),
}));
vi.mock("@/features/agents/tools/delegation_runs", () => ({ delegatedWorker: host.inspect }));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewShown: () => host.shown,
  spaceWindow: () => host.identity,
  useProfileWindowStore: (select: (s: unknown) => unknown) => select(host),
  useSpaceWindowStore: (select: (s: unknown) => unknown) => select(host),
  currentWindowId: () => host.windowId,
  currentProfile: () => host.profile,
}));
vi.mock("@/features/agents/channel-threads/thread_store", () => ({
  useThreadStore: Object.assign((select: (s: unknown) => unknown) => select(host.store), {
    getState: () => host.store,
  }),
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: Object.assign((select: (s: unknown) => unknown) => select(host.local), {
    getState: () => host.local,
  }),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "me" }));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => "me",
  readAPISessionGeneration: () => host.session,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/agents/tools/orchestration/host", () => ({ threadRuns: host.read }));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents/turns/turn_items_store", () => ({ useTurnItemsStore: () => ({}) }));
vi.mock("@/features/agents/runs/markdown/MistyMarkdown", () => ({ MistyMarkdown: () => null }));
vi.mock("./CoordinatorApprovals", () => ({ CoordinatorApprovals: () => null }));

const place = {
  agentId: "ada",
  channelId: "channel",
  spaceId: "space",
  projectId: "project",
  threadId: "thread",
};
const folder = "worker_11111111-2222-3333-4444-555555555555";
function page() {
  return (
    <SideChatAccess.Provider value={{ origin: place, account: "me", writable: true, single: true }}>
      <TasksPane conversationId="thread" />
    </SideChatAccess.Provider>
  );
}
const saved = (user = "me") => ({
  place,
  live: {},
  messages: [
    {
      nonce: "nonce",
      row: { id: "row", kind: "agent", thread_id: "thread", runner_user_id: user },
      turn: { invocationId: "parent", message: {}, done: true },
    },
  ],
});
beforeEach(() => {
  host.shown = true;
  host.session = 1;
  host.store = {
    threads: {
      thread: {
        place,
        messages: [],
        live: { nonce: { invocationId: "parent", userId: "me", mine: true, message: {} } },
      },
    },
    channels: {
      channel: {
        place,
        referenceSession: { accountId: "me", generation: 1 },
        threads: [{ id: "thread", space_id: "space", conversation_id: "channel" }],
      },
    },
  };
  host.invoke.mockReset();
  host.inspect.mockReset();
  host.read.mockReset().mockResolvedValue({
    runs: [
      {
        id: "run",
        objective: "Plan",
        tasks: [],
        gates: [],
        waiting: [],
        retained: [{ id: "worker", title: "Worker", state: "done", worktreeId: folder }],
      },
    ],
  });
});
afterEach(() => {
  cleanup();
  useSideThread.getState().close();
});

it("loads the current channel without a local chat, refreshes on completion and reveals the retained checkout", async () => {
  const view = render(page());
  await screen.findByRole("button", { name: "Show worktree" });
  expect(host.read).toHaveBeenCalledWith("parent", "thread", expect.any(AbortSignal), undefined, {
    account: "me",
    spaceId: "space",
    agentId: "ada",
    channelId: "channel",
  });
  host.store.threads = { thread: saved() };
  view.rerender(page());
  await waitFor(() => expect(host.read).toHaveBeenCalledTimes(2));
  fireEvent.click(await screen.findByRole("button", { name: "Show worktree" }));
  await waitFor(() =>
    expect(host.invoke).toHaveBeenCalledExactlyOnceWith("chat_folder_show", {
      conversation: folder,
      account: "me",
    }),
  );
});

it.each(["other runner", "expired session", "hidden tab"])("ignores %s", (reason) => {
  if (reason === "other runner") host.store.threads = { thread: saved("other") };
  if (reason === "expired session") host.session++;
  if (reason === "hidden tab") host.shown = false;
  render(page());
  expect(screen.queryByRole("button", { name: "Show worktree" })).toBeNull();
  expect(host.read).not.toHaveBeenCalled();
});

it("matches both parent run and nonce for a reused child ID, clearing detail on session change", async () => {
  const thread = saved();
  const source = thread.messages[0];
  source.turn.message = {
    subagents: [{ invocationId: "worker", goal: "Review", state: "completed" }],
  };
  thread.messages.push({
    ...source,
    nonce: "later",
    turn: { ...source.turn, invocationId: "later-run" },
  });
  host.store.threads = { thread };
  host.inspect.mockResolvedValue({ state: "completed", answer: "Verified" });
  useSideThread
    .getState()
    .show({
      kind: "helper",
      conversationId: "thread",
      runId: "parent",
      messageId: "nonce",
      helperId: "worker",
    });
  const view = render(page());
  expect(await screen.findByText("Verified")).toBeTruthy();
  expect(host.inspect).toHaveBeenCalledExactlyOnceWith(
    "parent",
    "worker",
    expect.objectContaining({ conversationId: "thread", stop: false }),
  );
  host.session++;
  view.rerender(page());
  expect(screen.queryByText("Verified")).toBeNull();
  expect(screen.getByText("This task is unavailable")).toBeTruthy();
  expect(host.inspect).toHaveBeenCalledTimes(1);
});
