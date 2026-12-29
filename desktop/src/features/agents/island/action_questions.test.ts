import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async () => undefined),
  remember: vi.fn(async () => undefined),
  attention: vi.fn(async () => undefined),
  tell: vi.fn(),
  request: vi.fn(async (): Promise<unknown> => ({ items: [] })),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@/api/client/request", () => ({ apiRequest: mocks.request }));
vi.mock("@tauri-apps/api/window", () => ({
  UserAttentionType: { Critical: 1 },
  getCurrentWindow: () => ({
    listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
      mocks.listeners.set(name, handler);
      return () => undefined;
    },
    requestUserAttention: mocks.attention,
  }),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents/grants/local_site_grants", () => ({
  rememberSiteGrant: mocks.remember,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  startTellingNativeTheAccount: mocks.tell,
}));

const {
  actionQuestionHasDetails,
  actionQuestionRemembers,
  actionQuestionText,
  actionQuestionVerb,
  answerActionQuestion,
  listenForActionQuestions,
  useActionQuestions,
  useFloatingQuestions,
} = await import("./action_questions");
type Question = Parameters<typeof actionQuestionText>[0];

const question = (over: Partial<Question> = {}): Question => ({
  id: "q1",
  kind: "payment",
  control: "Buy now",
  reason: "",
  site: "shop.test",
  origin: "https://shop.test",
  rememberable: true,
  agentId: "a1",
  taskId: "t1",
  ...over,
});

beforeEach(() => {
  useActionQuestions.setState({ items: [], openChat: "", openBotChat: "" });
  mocks.invoke.mockClear();
  mocks.remember.mockClear();
});
afterEach(() => void vi.useRealTimers());

const shown = () => renderHook(() => useFloatingQuestions()).result.current.map((q) => q.id);
const kept = (id: string, over: Record<string, unknown> = {}) =>
  question({
    id,
    question: { id, bot_id: "", state: "pending", session_id: "", ...over } as never,
  });

describe("action questions", () => {
  it("collects questions from native, replacing a repeat and dropping closed ones", () => {
    listenForActionQuestions();
    listenForActionQuestions();
    expect(mocks.tell).toHaveBeenCalledTimes(1);
    const ask = mocks.listeners.get("misty://agent-action-confirm")!;
    ask({ payload: question() });
    ask({ payload: question({ control: "Pay $5" }) });
    ask({ payload: question({ id: "q2" }) });
    expect(useActionQuestions.getState().items.map((item) => [item.id, item.control])).toEqual([
      ["q1", "Pay $5"],
      ["q2", "Buy now"],
    ]);
    expect(mocks.attention).toHaveBeenCalled();
    mocks.listeners.get("misty://agent-action-confirm-closed")!({ payload: { id: "q1" } });
    expect(useActionQuestions.getState().items.map((item) => item.id)).toEqual(["q2"]);
  });

  it("leaves a signed question to the chat it came from while that chat is on screen", () => {
    listenForActionQuestions();
    mocks.listeners.get("misty://agent-action-confirm")!({
      payload: question({ conversationId: "chat1", question: { id: "q1", bot_id: "" } as never }),
    });
    mocks.listeners.get("misty://agent-action-confirm")!({ payload: question({ id: "q2" }) });
    expect(useActionQuestions.getState().items[0]?.question?.state).toBe("pending");
    expect(shown()).toEqual(["q1", "q2"]);
    useActionQuestions.setState({ openChat: "chat1" });
    expect(shown()).toEqual(["q2"]);
  });

  it("leaves a Bot's question to the Bot's conversation while that is on screen", () => {
    useActionQuestions.setState({
      items: [kept("q1", { bot_id: "b1", session_id: "chat1" }), kept("q2", { bot_id: "b2" })],
      openChat: "chat1",
    });
    expect(shown()).toEqual(["q1", "q2"]);
    useActionQuestions.setState({ openBotChat: "chat1" });
    expect(shown()).toEqual(["q2"]);
  });

  it("takes a question away when its time is up", () => {
    vi.useFakeTimers();
    vi.setSystemTime("2026-12-26T10:00:00Z");
    useActionQuestions.setState({
      items: [kept("q1", { expires_at: "2026-12-26T10:00:10Z" }), question({ id: "q2" })],
    });
    const { result } = renderHook(() => useFloatingQuestions());
    expect(result.current.map((q) => q.id)).toEqual(["q1", "q2"]);
    act(() => void vi.advanceTimersByTime(11_000));
    expect(result.current.map((q) => q.id)).toEqual(["q2"]);
  });

  it("drops what closed while the background program was away", async () => {
    listenForActionQuestions();
    const back = mocks.listeners.get("misty://host-connected")!;
    back({ payload: {} });
    expect(mocks.request).not.toHaveBeenCalled();
    useActionQuestions.setState({ items: [kept("q1"), kept("q2"), question({ id: "q3" })] });
    mocks.request.mockResolvedValueOnce({ items: [{ id: "w1", question: { id: "q2" } }] });
    back({ payload: {} });
    await vi.waitFor(() => expect(shown()).toEqual(["q2", "q3"]));
    // Offline, nobody knows, so nothing goes.
    mocks.request.mockRejectedValueOnce(new Error("offline"));
    back({ payload: {} });
    await Promise.resolve();
    expect(shown()).toEqual(["q2", "q3"]);
  });

  it("remembers the site when allowed always, then answers native", async () => {
    useActionQuestions.setState({ items: [question()] });
    await answerActionQuestion("q1", true, true);
    expect(mocks.remember).toHaveBeenCalledWith({
      agentId: "a1",
      kind: "payment",
      origin: "https://shop.test",
    });
    expect(mocks.invoke).toHaveBeenCalledWith("agent_action_confirm", { id: "q1", allow: true });
    expect(useActionQuestions.getState().items).toEqual([]);
  });

  it("does not remember a denial or a question that can't be remembered", async () => {
    useActionQuestions.setState({
      items: [question(), question({ id: "q2", rememberable: false })],
    });
    await answerActionQuestion("q1", false, true);
    await answerActionQuestion("q2", true, true);
    expect(mocks.remember).not.toHaveBeenCalled();
    expect(mocks.invoke).toHaveBeenCalledTimes(2);
  });

  it("drops the question even when native refuses the answer", async () => {
    useActionQuestions.setState({ items: [question()] });
    mocks.invoke.mockRejectedValueOnce(new Error("gone"));
    await expect(answerActionQuestion("q1", true)).rejects.toThrow("gone");
    expect(useActionQuestions.getState().items).toEqual([]);
  });

  it("says what the agent wants to do", () => {
    expect(actionQuestionText(question(), "Scout")).toBe(
      "Scout wants to pay or buy on shop.test: Buy now.",
    );
    expect(actionQuestionText(question({ kind: "send", control: "", site: "" }), "Scout")).toBe(
      "Scout wants to send a message.",
    );
    expect(
      actionQuestionText(question({ kind: "delete", control: "line one\nline two" }), "Scout"),
    ).toBe("Scout wants to delete something on shop.test:");
    expect(actionQuestionHasDetails({ control: "x".repeat(121) })).toBe(true);
    expect(actionQuestionHasDetails({ control: "short" })).toBe(false);
    expect(actionQuestionVerb({ kind: "publish" })).toBe("post or publish");
    expect(actionQuestionRemembers({ kind: "account", origin: "https://a.test" })).toBe(
      "Always allow using your account on https://a.test",
    );
    expect(actionQuestionRemembers({ kind: "action", origin: "https://a.test" })).toBe(
      "Always allow take this step on https://a.test while the chat is in Auto",
    );
  });
});
