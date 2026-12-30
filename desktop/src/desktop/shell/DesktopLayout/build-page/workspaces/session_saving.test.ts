import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { interruptedTurn, type ConversationTurn } from "@misty/work/conversation/saved_turns";
import type { AiInvocationEvent } from "@/features/agents/transcript";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";
import {
  followServerTurns,
  forgetSavedConversation,
  keepOwnTurn,
  loadSavedTurns,
  resetSessionSaving,
  settleOpenTurns,
  trackConversation,
} from "./session_saving";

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
  runState: vi.fn(),
  follow: vi.fn(),
  request: vi.fn(),
  events: vi.fn(),
}));
vi.mock("@/features/sessions", () => ({
  savedConversations: mocks.saved,
  uploadSoon: mocks.uploadSoon,
  useSessionRegistry: { getState: () => ({ updateStatus: mocks.updateStatus }) },
}));
vi.mock("@/features/agents/transcript", () => ({
  readRunState: mocks.runState,
  subscribeToAiInvocation: mocks.follow,
}));
vi.mock("@/api/client/request", () => ({ apiRequest: mocks.request }));
vi.mock("@/api/account_events", () => ({ subscribeAccountEvents: mocks.events }));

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
  expect(savedIds()).toEqual([]);

  store().rekeyRun("c1", "wrun_1", "r1");
  await vi.advanceTimersByTimeAsync(0);
  expect(savedIds()).toEqual([["r1:running"]]);

  for (const delta of ["a", "b", "c"])
    store().appendEvent("c1", "r1", "text_delta", { delta }, { status: "running" });
  await vi.advanceTimersByTimeAsync(100);
  expect(savedIds()).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(2_000);
  expect(savedIds()).toHaveLength(2);

  store().appendEvent("c1", "r1", "completed", {}, { status: "completed", clearActive: true });
  await vi.advanceTimersByTimeAsync(0);
  expect(savedIds().at(-1)).toEqual(["r1:completed"]);
  expect(mocks.uploadSoon).toHaveBeenCalledTimes(3);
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

it("ends what stopped with Misty, and follows an agent that still works", async () => {
  mocks.saved.unfinished.mockResolvedValue([
    { details, turn: turn("gone", 1, "needs_you") },
    { details, turn: turn("alive", 2, "running") },
  ]);
  mocks.runState.mockImplementation(async (id: string) => (id === "gone" ? "missing" : "running"));
  let hear: (event: AiInvocationEvent) => void = () => undefined;
  const stop = vi.fn();
  mocks.follow.mockImplementation((_id, handlers) => {
    hear = handlers.onEvent;
    return stop;
  });
  await settleOpenTurns("me");
  expect(savedIds()[0]).toEqual(["gone:canceled"]);
  expect(store().sessions.c1?.activeRunId).toBe("alive");

  hear({ type: "response.delta", delta: "Hello" } as AiInvocationEvent);
  hear({ type: "invocation.completed" } as AiInvocationEvent);
  await vi.advanceTimersByTimeAsync(0);
  expect(turns().at(-1)).toMatchObject({ status: "completed" });
  expect(savedIds().at(-1)).toEqual(["alive:completed"]);
  expect(stop).toHaveBeenCalled();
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

const ownRun = { ...run("own", 1), by_itself: true };
const endedAtMs = Date.parse("2026-12-22T10:03:00.000Z");
const keep = () => keepOwnTurn("me", details, ownRun);
/** Saves the way the database does, so a second look finds what the first one wrote. */
function keepInMemory(saved: ConversationTurn[]) {
  const byId = new Map(saved.map((item) => [item.run.id, item]));
  mocks.saved.save.mockImplementation(async (_account, _details, list: ConversationTurn[]) => {
    for (const item of list) byId.set(item.run.id, item);
    return true;
  });
  const all = () =>
    [...byId.values()].sort((a, b) => a.run.created_at!.localeCompare(b.run.created_at!));
  mocks.saved.page.mockImplementation(async () => ({ turns: all(), hasOlder: false }));
  mocks.saved.unfinished.mockImplementation(async () =>
    all()
      .filter((item) => item.status === "running")
      .map((item) => ({ details, turn: item })),
  );
  return byId;
}

it("follows a turn that ran without a window by its run, and keeps it once", async () => {
  const saved = keepInMemory([turn("before", 0), turn("after", 5)]);
  mocks.runState.mockResolvedValue("completed");
  let hear: (event: AiInvocationEvent) => void = () => undefined;
  mocks.follow.mockImplementation((_id, handlers) => {
    hear = handlers.onEvent;
    return () => undefined;
  });
  vi.setSystemTime("2026-12-23T08:00:00.000Z");
  expect(await keep()).toBe(false);
  // Two windows, or two notices, may ask at the same time.
  await Promise.all([settleOpenTurns("me"), settleOpenTurns("me")]);
  expect(mocks.follow).toHaveBeenCalledTimes(1);
  expect(await keep()).toBe(false);

  hear({ type: "response.delta", delta: "All tests pass." } as AiInvocationEvent);
  hear({ type: "invocation.completed", endedAtMs } as AiInvocationEvent);
  await vi.advanceTimersByTimeAsync(0);
  expect(await keep()).toBe(true);
  expect(await keep()).toBe(true);
  expect([...saved.keys()].sort()).toEqual(["after", "before", "own"]);
  const kept = saved.get("own")!;
  expect(kept).toMatchObject({ status: "completed", run: { by_itself: true } });
  // It ended last night, not when it was shown.
  expect(kept.events.at(-1)?.timestamp).toBe("2026-12-22T10:03:00.000Z");
  await loadSavedTurns("me", "c1");
  expect(turns().map((item) => item.run.id)).toEqual(["before", "own", "after"]);
});

it("shows a turn again that was taken for one that was cut off", async () => {
  const saved = keepInMemory([interruptedTurn({ ...turn("own", 1, "running"), run: ownRun }, "")]);
  await loadSavedTurns("me", "c1");
  expect(await keep()).toBe(false);
  expect(saved.get("own")?.status).toBe("running");
  mocks.runState.mockResolvedValue("running");
  mocks.follow.mockReturnValue(() => undefined);
  await settleOpenTurns("me");
  expect(store().sessions.c1?.activeRunId).toBe("own");
});

it("puts nothing into a conversation that was deleted", async () => {
  mocks.saved.page.mockResolvedValue({ turns: [], hasOlder: false });
  mocks.saved.save.mockResolvedValue(false);
  expect(await keep()).toBe(true);
});
