import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ChatTurnNotice, OwnChatTurn } from "@/features/agents/transcript";
import { useSessionRegistry, type AgentSession } from "@/features/sessions";
import { followChatsThatGoOn } from "./chats_go_on";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";

const mocks = vi.hoisted(() => ({
  take: vi.fn(),
  run: vi.fn(),
  own: vi.fn(),
  shown: vi.fn(),
  notify: vi.fn(),
  runPrompt: vi.fn(),
  open: vi.fn(),
  keep: vi.fn(),
  settle: vi.fn(),
  hear: { notice: (_: unknown) => {}, back: () => {} },
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));
vi.mock("@/api/client/request", () => ({ apiRequest: vi.fn(), apiResponse: vi.fn() }));
vi.mock("@/features/agents", () => ({ engineRunId: async (key: string) => `run:${key}` }));
vi.mock("@/features/agents/transcript", () => ({
  chatTurns: {
    take: mocks.take,
    run: mocks.run,
    own: mocks.own,
    shown: mocks.shown,
    follow: (notice: (notice: unknown) => void, back: () => void) => {
      mocks.hear = { notice, back };
      return () => undefined;
    },
  },
}));
vi.mock("./open_workspace", () => ({ openWorkspace: mocks.open }));
vi.mock("./session_saving", () => ({
  keepOwnTurn: mocks.keep,
  loadSavedTurns: async () => undefined,
  settleOpenTurns: mocks.settle,
  trackConversation: vi.fn(),
}));
vi.mock("./run_prompt", () => ({
  nativeSessionId: async ({ conversationId }: { conversationId: string }) =>
    conversationId.includes(":") ? `hash-${conversationId.length}` : conversationId,
  runKey: (workspace: string, turn: string) => `${workspace}-${turn}`,
  runPrompt: mocks.runPrompt,
}));

const store = () => useWorkspaceStructuredSessionStore.getState();
const pass = (ms = 10) => vi.advanceTimersByTimeAsync(ms);
const tell = (notice: ChatTurnNotice) => {
  mocks.hear.notice(notice);
  return pass();
};
const typeSomething = (chat: string, id: string) =>
  store().startRun(chat, {
    id,
    owner_user_id: "me",
    session_id: chat,
    prompt: "Typed",
  });
const end = (chat: string, id: string) =>
  store().appendEvent(chat, id, "completed", {}, { status: "completed", clearActive: true });
const chat = (sessionId: string, more: Partial<AgentSession> = {}) =>
  useSessionRegistry.getState().upsertSession({
    sessionId,
    account: "me",
    workspaceId: "w1",
    agentName: "Fix it",
    provider: "claude",
    status: "idle",
    ...more,
  } as AgentSession);

/** What waits for each chat, as the background program keeps it. */
let waiting: Record<string, string[]> = {};
let stop = () => {};
const start = async () => {
  stop = followChatsThatGoOn({ account: "me", deviceId: "mac", scope: "scope" });
  await pass();
};
const ran = () =>
  mocks.runPrompt.mock.calls.map(([session, prompt, options]) => [
    session.conversationId,
    prompt,
    options,
  ]);

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  waiting = {};
  mocks.take.mockImplementation(async (session: string) => {
    const turn = waiting[session]?.shift();
    return turn ? { turn, session_id: session, prompt: `Reports of ${turn}` } : null;
  });
  mocks.run.mockResolvedValue(true);
  mocks.own.mockResolvedValue([]);
  mocks.shown.mockResolvedValue(undefined);
  mocks.settle.mockResolvedValue(undefined);
  mocks.open.mockResolvedValue({ name: "Misty", folder: "/code/misty" });
  mocks.runPrompt.mockImplementation(async (session, _prompt, { turn }) => {
    typeSomething(session.conversationId, turn);
    return { ok: true };
  });
  store().resetAll();
  useSessionRegistry.setState({ account: "me", sessionsById: {}, hydrated: true });
  chat("s1");
});
afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.resetAllMocks();
});

it("runs what waits for a chat as a turn nobody typed, after saying which run it is", async () => {
  await start();
  waiting.s1 = ["wake-1"];
  await tell({ type: "chat_waiting", session_id: "s1" });
  expect(ran()).toEqual([["s1", "Reports of wake-1", { turn: "wake-1", byItself: true }]]);
  expect(mocks.run.mock.calls).toEqual([["wake-1", "run:w1-wake-1"]]);
  expect(mocks.run.mock.invocationCallOrder[0]).toBeLessThan(
    mocks.runPrompt.mock.invocationCallOrder[0]!,
  );
});

it("picks up what came while Misty was closed, once for each chat", async () => {
  chat("w1:chat:terminal");
  chat("old", { archived: true });
  waiting = { s1: ["wake-1"], "hash-16": ["wake-2"], old: ["wake-3"] };
  await start();
  expect(ran().map(([id]) => id)).toEqual(["s1", "w1:chat:terminal"]);
  expect(mocks.take).not.toHaveBeenCalledWith("old");
});

it("leaves what waits alone until the turn that runs in the chat is over", async () => {
  await start();
  mocks.take.mockClear();
  typeSomething("s1", "typed");
  waiting.s1 = ["wake-1"];
  await tell({ type: "chat_waiting", session_id: "s1" });
  await tell({ type: "chat_waiting", session_id: "s1" });
  expect(mocks.take).not.toHaveBeenCalled();
  end("s1", "typed");
  await pass();
  expect(ran()).toHaveLength(1);
});

it("gives a turn back that this window can't run", async () => {
  await start();
  mocks.open.mockRejectedValue(new Error("The folder is gone."));
  waiting.s1 = ["wake-1"];
  await tell({ type: "chat_waiting", session_id: "s1" });
  expect(mocks.run.mock.calls).toEqual([["wake-1", null]]);
  expect(ran()).toEqual([]);
});

it("starts nothing when the background program doesn't want the turn run here any more", async () => {
  await start();
  mocks.run.mockResolvedValue(false);
  waiting.s1 = ["wake-1"];
  await tell({ type: "chat_waiting", session_id: "s1" });
  expect(mocks.run.mock.calls).toEqual([["wake-1", "run:w1-wake-1"]]);
  expect(ran()).toEqual([]);
});

it("gives a turn back whose run Misty closed on right as it began", async () => {
  await start();
  typeSomething("s1", "run:w1-wake-1");
  end("s1", "run:w1-wake-1");
  waiting.s1 = ["wake-1"];
  await tell({ type: "chat_waiting", session_id: "s1" });
  expect(mocks.run.mock.calls).toEqual([["wake-1", null]]);
  expect(ran()).toEqual([]);
});

const own = (run_id: string, more: Partial<OwnChatTurn> = {}): OwnChatTurn => ({
  run_id,
  session_id: "s1",
  engine: "claude",
  prompt: "Reports",
  folder: "/code/misty",
  started_at: 1_766_000_000,
  state: "done",
  ready: true,
  ...more,
});

it("puts turns that ran without a window into their chats, and says so once they are whole", async () => {
  mocks.own.mockResolvedValue([own("wake-1"), own("gone", { session_id: "deleted" })]);
  mocks.keep.mockResolvedValueOnce(false);
  await start();
  expect(mocks.keep).toHaveBeenCalledExactlyOnceWith(
    "me",
    { id: "s1", workspaceId: "w1", engineId: "claude", title: "Fix it", folder: "/code/misty" },
    expect.objectContaining({
      id: "wake-1",
      by_itself: true,
      session_id: "s1",
      created_at: new Date(1_766_000_000_000).toISOString(),
    }),
  );
  expect(mocks.settle).toHaveBeenCalled();
  expect(mocks.shown.mock.calls).toEqual([[["gone"]]]);

  mocks.keep.mockResolvedValueOnce(true);
  mocks.own.mockResolvedValueOnce([own("wake-1")]);
  await pass(3_000);
  expect(mocks.shown.mock.calls.at(-1)).toEqual([["wake-1"]]);
  mocks.own.mockClear();
  await pass(30_000);
  expect(mocks.own).not.toHaveBeenCalled();
});

it("waits for a turn that only just started, and sends what was typed meanwhile", async () => {
  await start();
  mocks.own.mockResolvedValue([own("wake-1", { ready: false, state: "running" })]);
  await tell({ type: "chat_turn", session_id: "s1", run_id: "wake-1" });
  expect(mocks.keep).not.toHaveBeenCalled();
  store().enqueuePrompt("s1", "And the docs", "me");
  mocks.own.mockResolvedValue([own("wake-1")]);
  mocks.keep.mockResolvedValue(true);
  await pass(3_000);
  expect(mocks.shown).toHaveBeenCalledWith(["wake-1"]);
  expect(ran()).toEqual([["s1", "And the docs", { files: undefined }]]);
});

it("tells the owner when a chat won't go on", async () => {
  await start();
  await tell({ type: "wake_ended", session_id: "s1", message: "It used up its time." });
  expect(mocks.notify).toHaveBeenCalledWith({ message: "It used up its time." });
});
