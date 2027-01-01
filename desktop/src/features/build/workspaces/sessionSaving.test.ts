import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import type { AiInvocationEvent } from "@features/agents/transcript";
import { useWorkspaceStructuredSessionStore } from "./workspaceStructuredSessionStore";
import {
  followServerTurns,
  followTurn,
  forgetSavedConversation,
  loadSavedTurns,
  hostKeeps,
  resetSessionSaving,
  settleOpenTurns,
  trackConversation,
} from "./sessionSaving";

const mocks = vi.hoisted(() => ({
  saved: {
    available: () => true,
    save: vi.fn(),
    page: vi.fn(),
    unfinished: vi.fn(),
    move: vi.fn(),
    forget: vi.fn(),
  },
  uploadSoon: vi.fn(),
  updateStatus: vi.fn(),
  open: vi.fn(),
  follow: vi.fn(),
  request: vi.fn(),
  events: vi.fn(),
}));
vi.mock("@features/agents/sessions", () => ({
  savedConversations: mocks.saved,
  uploadSoon: mocks.uploadSoon,
  useSessionRegistry: { getState: () => ({ updateStatus: mocks.updateStatus, sessionsById: {} }) },
}));
vi.mock("@features/agents/transcript", () => ({
  threads: { open: mocks.open },
  subscribeToAiInvocation: mocks.follow,
}));
vi.mock("@api/client/request", () => ({ apiRequest: mocks.request }));
vi.mock("@api/accountEvents", () => ({ subscribeAccountEvents: mocks.events }));

const details = { id: "c1", workspaceId: "w1", engineId: "claude", title: "Fix it" };
const store = () => useWorkspaceStructuredSessionStore.getState();
const turns = () => store().sessions.c1?.runs ?? [];
const run = (id: string, minute = 0) => ({
  id,
  owner_user_id: "me",
  session_id: "c1",
  prompt: `Request ${id}`,
  created_at: `2026-12-22T10:0${minute}:00.000Z`,
});
const turn = (
  id: string,
  minute: number,
  status: ConversationTurn["status"] = "completed",
): ConversationTurn => ({
  run: run(id, minute),
  events: [
    { run_id: id, seq: 1, kind: "accepted", timestamp: run(id, minute).created_at, payload: {} },
  ],
  nextSeq: 2,
  status,
});
const savedIds = () =>
  mocks.saved.save.mock.calls.map(([, , list]) =>
    (list as ConversationTurn[]).map((item) => `${item.run.id}:${item.status}`),
  );

beforeEach(() => {
  vi.useFakeTimers();
  mocks.saved.save.mockResolvedValue(true);
  mocks.saved.forget.mockResolvedValue(undefined);
  mocks.saved.unfinished.mockResolvedValue([]);
  mocks.events.mockReturnValue(() => undefined);
  mocks.open.mockResolvedValue({ account: "me", tickets: [] });
});
afterEach(() => {
  resetSessionSaving();
  store().resetAll();
  vi.useRealTimers();
  vi.clearAllMocks();
});

it("saves a turn when its agent starts, now and then while it writes, and at once when it ends", async () => {
  trackConversation("me", details);
  store().startRun("c1", run("wrun_1"));
  await vi.advanceTimersByTimeAsync(5_000);
  // The conversation is kept as soon as somebody writes in it, its turn once the agent starts.
  expect(savedIds()).toEqual([[]]);

  store().rekeyRun("c1", "wrun_1", "r1");
  await vi.advanceTimersByTimeAsync(0);
  expect(savedIds()).toEqual([[], ["r1:running"]]);

  for (const delta of ["a", "b", "c"])
    store().appendEvent("c1", "r1", "text_delta", { delta }, { status: "running" });
  await vi.advanceTimersByTimeAsync(100);
  expect(savedIds()).toHaveLength(2);
  await vi.advanceTimersByTimeAsync(2_000);
  expect(savedIds()).toHaveLength(3);

  store().appendEvent("c1", "r1", "completed", {}, { status: "completed", clearActive: true });
  await vi.advanceTimersByTimeAsync(0);
  expect(savedIds().at(-1)).toEqual(["r1:completed"]);
  expect(mocks.uploadSoon).toHaveBeenCalledTimes(4);
});

it("shows saved turns before the new ones, and doesn't save them again", async () => {
  mocks.saved.page.mockResolvedValue({ turns: [turn("r1", 1), turn("r2", 2)], hasOlder: true });
  trackConversation("me", details);
  store().startRun("c1", run("r3", 3));
  await loadSavedTurns("me", "c1");
  await vi.advanceTimersByTimeAsync(3_000);
  expect(turns().map((item) => item.run.id)).toEqual(["r1", "r2", "r3"]);
  expect(store().sessions.c1).toMatchObject({ activeRunId: "r3", hasOlder: true });
  expect(savedIds()).toEqual([["r3:running"]]);
});

it("ends what an older Misty left open, and leaves alone what the host still runs", async () => {
  mocks.saved.unfinished.mockResolvedValue([
    { details, turn: turn("gone", 1, "needs_you") },
    { details, turn: turn("alive", 2, "running") },
  ]);
  mocks.open.mockResolvedValue({ account: "me", tickets: [{ id: "alive" }] });
  await settleOpenTurns("me");
  expect(savedIds()).toEqual([["gone:canceled"]]);
});

it("ends nothing while it isn't known what still runs", async () => {
  mocks.saved.unfinished.mockResolvedValue([{ details, turn: turn("r1", 1, "running") }]);
  mocks.open.mockRejectedValue(new Error("The background program is away."));
  await settleOpenTurns("me");
  expect(mocks.saved.save).not.toHaveBeenCalled();
});

it("shows a turn of the host as it goes, and never saves it", async () => {
  let hear: (event: AiInvocationEvent) => void = () => undefined;
  const stop = vi.fn();
  mocks.follow.mockImplementation((_id, handlers) => {
    hear = handlers.onEvent;
    return stop;
  });
  hostKeeps("r1");
  followTurn("me", details, turn("r1", 1, "running"));
  followTurn("me", details, turn("r1", 1, "running"));
  expect(mocks.follow).toHaveBeenCalledOnce();
  expect(store().sessions.c1?.activeRunId).toBe("r1");

  hear({ type: "response.delta", delta: "Hello" } as AiInvocationEvent);
  hear({ type: "invocation.completed" } as AiInvocationEvent);
  await vi.advanceTimersByTimeAsync(3_000);
  expect(turns().at(-1)).toMatchObject({ status: "completed" });
  expect(stop).toHaveBeenCalled();
  // Only the conversation itself is saved from here.
  expect(savedIds().flat()).toEqual([]);
});

it("follows a conversation on another computer and saves nothing of it here", async () => {
  let hear: (event: { topic: string; id?: string }) => void = () => undefined;
  mocks.events.mockImplementation((_account, listener) => {
    hear = listener;
    return () => undefined;
  });
  mocks.request.mockResolvedValueOnce({
    turns: [{ change: 4, document: turn("r1", 1, "running") }],
    has_more: false,
  });
  const problem = vi.fn();
  const stop = followServerTurns("me", "c1", problem);
  await vi.advanceTimersByTimeAsync(0);
  expect(store().sessions.c1?.activeRunId).toBe("r1");

  mocks.request.mockResolvedValueOnce({ turns: [{ change: 5, document: turn("r1", 1) }] });
  hear({ topic: "conversation", id: "another" });
  hear({ topic: "conversation", id: "c1" });
  await vi.advanceTimersByTimeAsync(0);
  expect(mocks.request).toHaveBeenCalledTimes(2);
  expect(mocks.request.mock.calls[1]![0]).toContain("after=4");
  expect(store().sessions.c1?.activeRunId).toBeNull();

  mocks.request.mockRejectedValueOnce(new Error("offline"));
  hear({ topic: "reset" });
  await vi.advanceTimersByTimeAsync(0);
  expect(problem.mock.calls.map(([failed]) => failed)).toEqual([false, false, true]);
  expect(mocks.saved.save).not.toHaveBeenCalled();
  stop();
});

it("doesn't bring a deleted conversation back when its run ends", async () => {
  trackConversation("me", details);
  store().startRun("c1", run("r1"));
  await vi.advanceTimersByTimeAsync(0);
  await forgetSavedConversation("me", "c1");
  mocks.saved.save.mockClear();
  store().appendEvent("c1", "r1", "completed", {}, { status: "completed" });
  await vi.advanceTimersByTimeAsync(3_000);
  expect(mocks.saved.save).not.toHaveBeenCalled();
  expect(turns()).toEqual([]);
});
