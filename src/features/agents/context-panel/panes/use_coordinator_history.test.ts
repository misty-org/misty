import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useCoordinatorHistory } from "./use_coordinator_history";

const host = vi.hoisted(() => {
  const state = () => ({
    generation: 1,
    account: "owner",
    windowId: "window",
    profile: { id: "profile" },
    identity: { spaceId: "team" as string | null },
    store: {
      accountId: "owner",
      conversations: [
        {
          id: "chat",
          agentId: "agent",
          spaceId: "team" as string | undefined,
          messages: [{ role: "assistant", invocationId: "parent" }],
        },
      ],
    },
  });
  return { state, ...state(), threadRuns: vi.fn(), invoke: vi.fn() };
});

vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: Object.assign((read: (s: unknown) => unknown) => read(host.store), {
    getState: () => host.store,
  }),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => host.account }));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => host.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  useProfileWindowStore: (read: (s: unknown) => unknown) => read(host),
  useSpaceWindowStore: (read: (s: unknown) => unknown) => read(host),
  currentProfile: () => host.profile,
  currentWindowId: () => host.windowId,
  spaceWindow: () => host.identity,
}));
vi.mock("@/features/agents/tools/orchestration/host", () => ({ threadRuns: host.threadRuns }));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));

const worktreeId = "worker_11111111-2222-3333-4444-555555555555";
const snapshot = (id = worktreeId) => ({
  runs: [{ id: "run", retained: [{ id: "assignment", worktreeId: id }] }],
});

beforeEach(() => {
  Object.assign(host, host.state());
  host.threadRuns.mockReset().mockResolvedValue(snapshot());
  host.invoke.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

async function view() {
  const hook = renderHook(() => useCoordinatorHistory("chat", "parent"));
  await waitFor(() => expect(hook.result.current.runs).toHaveLength(1));
  return { ...hook, show: () => hook.result.current.onShowWorktree("run", "assignment") };
}

it.each(["team", null])(
  "reveals the exact assignment in %s only after a fresh scoped lookup",
  async (space) => {
    host.identity.spaceId = space;
    host.store.conversations[0].spaceId = space ?? undefined;
    const { show } = await view();
    expect(host.invoke).not.toHaveBeenCalled();
    await show();
    expect(host.threadRuns).toHaveBeenCalledTimes(2);
    expect(host.threadRuns).toHaveBeenLastCalledWith(
      "parent",
      "chat",
      expect.any(AbortSignal),
      undefined,
      { account: "owner", agentId: "agent", spaceId: space ?? "" },
    );
    expect(host.invoke).toHaveBeenCalledExactlyOnceWith("chat_folder_show", {
      conversation: worktreeId,
      account: "owner",
    });
  },
);

it("rejects malformed IDs and unknown runs and assignments before lookup", async () => {
  host.threadRuns.mockResolvedValue(snapshot("worker_../other"));
  const { show, result } = await view();
  await expect(show()).rejects.toThrow();
  await expect(result.current.onShowWorktree("other", "assignment")).rejects.toThrow();
  await expect(result.current.onShowWorktree("run", "other")).rejects.toThrow();
  expect(host.threadRuns).toHaveBeenCalledTimes(1);
  expect(host.invoke).not.toHaveBeenCalled();
});

it("refuses to substitute a different worktree after a poll", async () => {
  const { show } = await view();
  host.threadRuns.mockResolvedValue(snapshot("worker_22222222-2222-3333-4444-555555555555"));
  await expect(show()).rejects.toThrow();
  expect(host.invoke).not.toHaveBeenCalled();
});

it.each([
  [
    "profile",
    (): void => {
      host.profile.id = "new";
    },
  ],
  [
    "window",
    (): void => {
      host.windowId = "new";
    },
  ],
  [
    "Space",
    (): void => {
      host.identity = { spaceId: "new" };
    },
  ],
  [
    "account",
    (): void => {
      host.account = "new";
    },
  ],
  [
    "session",
    (): void => {
      host.generation++;
    },
  ],
  [
    "thread",
    (): void => {
      host.store.conversations[0].id = "new";
    },
  ],
  [
    "agent",
    (): void => {
      host.store.conversations[0].agentId = "new";
    },
  ],
  [
    "turn",
    (): void => {
      host.store.conversations[0].messages[0].invocationId = "new";
    },
  ],
] as const)("cancels when %s changes during the lookup", async (_, change) => {
  const { show } = await view();
  host.threadRuns.mockImplementationOnce(async () => {
    change();
    return snapshot();
  });
  await expect(show()).rejects.toThrow();
  expect(host.invoke).not.toHaveBeenCalled();
});

it("does not let an unmounted pane reveal the old thread", async () => {
  const { result, unmount } = await view();
  const show = result.current.onShowWorktree;
  unmount();
  await expect(show("run", "assignment")).rejects.toThrow();
  expect(host.invoke).not.toHaveBeenCalled();
});

it("rejects a worker review after the thread changes, including a delayed verify inside the ledger", async () => {
  const { result } = await view();
  const request = {
    acknowledged: true,
    settlements: [{ run: "run", dispatchId: "assignment", settlement: "one" }],
  };
  const review = result.current.onAcknowledge;
  host.threadRuns.mockImplementationOnce(
    async (
      _run: string,
      _chat: string,
      _signal: AbortSignal,
      action: { verify: () => void },
    ): Promise<ReturnType<typeof snapshot>> => {
      host.profile.id = "another";
      action.verify();
      return snapshot();
    },
  );
  await expect(review(request)).rejects.toThrow("Reopen this chat");
  await expect(review(request)).rejects.toThrow("Reopen this chat");
  expect(host.threadRuns).toHaveBeenCalledTimes(2);
  expect(host.invoke).not.toHaveBeenCalled();
});
