import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { startConversationUploads, uploadSoon } from "./conversation_uploads";
import type { UnsentConversation } from "./saved_conversations";

const mocks = vi.hoisted(() => ({
  request: vi.fn(),
  unsent: vi.fn(),
  markSent: vi.fn(),
  forget: vi.fn(),
}));
vi.mock("@/api/client/request", () => ({ apiRequest: mocks.request }));
vi.mock("./saved_conversations", () => ({ savedConversations: mocks }));

const refused = (status: number) => Object.assign(new Error("refused"), { status });
const unsent = (more: Partial<UnsentConversation> = {}): UnsentConversation => ({
  conversation: "c1",
  workspaceId: "w1",
  engineId: "claude",
  title: "Fix it",
  revision: 0,
  sentAs: "",
  openTurn: "r1",
  openState: "running",
  turns: [{ id: "r1", state: "running", startedAt: 0, change: 3, document: "{}" }],
  ...more,
});
const calls = () =>
  mocks.request.mock.calls.map(([path, init]) => `${init?.method ?? "GET"} ${path}`);
const onFull = vi.fn();
let stop = () => {};
const start = () => {
  stop = startConversationUploads({
    account: "me",
    deviceId: "mac",
    threadOf: () => "t1",
    archived: () => false,
    onFull,
  });
};

beforeEach(() => {
  vi.useFakeTimers();
  mocks.unsent.mockResolvedValue(null);
  mocks.markSent.mockResolvedValue(undefined);
  mocks.forget.mockResolvedValue(undefined);
  mocks.request.mockResolvedValue({ revision: 1 });
});
afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.resetAllMocks();
});

it("sends the conversation first and then its turns, and only the turns when nothing else changed", async () => {
  mocks.unsent.mockResolvedValueOnce(unsent());
  start();
  await vi.advanceTimersByTimeAsync(0);
  expect(calls()).toEqual(["PUT /me/agent-sessions", "PUT /me/agent-sessions/c1/turns"]);
  const [, , sent] = mocks.markSent.mock.calls[0]!;
  expect(sent).toMatchObject({ revision: 1, turns: [{ id: "r1", change: 3 }] });

  mocks.request.mockClear();
  mocks.unsent.mockResolvedValueOnce(unsent({ revision: 1, sentAs: sent.sentAs }));
  uploadSoon();
  await vi.advanceTimersByTimeAsync(0);
  expect(calls()).toEqual(["PUT /me/agent-sessions/c1/turns"]);
});

it("doesn't send a turn it can't clean, and doesn't wait for it either", async () => {
  mocks.unsent.mockResolvedValueOnce(
    unsent({ turns: [{ id: "r1", state: "completed", startedAt: 0, change: 1, document: null }] }),
  );
  start();
  await vi.advanceTimersByTimeAsync(0);
  expect(calls()).toEqual(["PUT /me/agent-sessions"]);
  expect(mocks.markSent).toHaveBeenCalled();
});

it("forgets a conversation another device deleted", async () => {
  mocks.request.mockRejectedValue(refused(404));
  mocks.unsent.mockResolvedValueOnce(unsent({ revision: 4 }));
  start();
  await vi.advanceTimersByTimeAsync(0);
  expect(mocks.forget).toHaveBeenCalledWith("me", "c1");
  expect(mocks.markSent).not.toHaveBeenCalled();
});

it("tries again later, and says once that the account is full", async () => {
  mocks.unsent.mockResolvedValue(unsent());
  mocks.request.mockRejectedValue(refused(507));
  start();
  await vi.advanceTimersByTimeAsync(20_000);
  expect(mocks.request.mock.calls.length).toBeGreaterThan(1);
  expect(onFull).toHaveBeenCalledOnce();

  mocks.request.mockResolvedValue({ revision: 1 });
  mocks.unsent.mockResolvedValueOnce(unsent()).mockResolvedValue(null);
  window.dispatchEvent(new Event("online"));
  await vi.advanceTimersByTimeAsync(0);
  expect(mocks.markSent).toHaveBeenCalledOnce();
});
