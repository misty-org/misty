import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async () => undefined),
  remember: vi.fn(async () => undefined),
  attention: vi.fn(async () => undefined),
  tell: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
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
  dockQuestionsFor,
  listenForActionQuestions,
  useActionQuestions,
  useDockedQuestionAgents,
  useIslandQuestions,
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
  useActionQuestions.setState({ items: [] });
  useDockedQuestionAgents.setState({ counts: {} });
  mocks.invoke.mockClear();
  mocks.remember.mockClear();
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

  it("leaves a question out of the island while its agent's chat shows it", () => {
    useActionQuestions.setState({ items: [question(), question({ id: "q2", agentId: "a2" })] });
    const { result } = renderHook(() => useIslandQuestions());
    expect(result.current.map((item) => item.id)).toEqual(["q1", "q2"]);
    let undock = () => undefined as void;
    act(() => {
      undock = dockQuestionsFor("a1");
      dockQuestionsFor("a1")();
    });
    expect(result.current.map((item) => item.id)).toEqual(["q2"]);
    act(() => undock());
    expect(result.current.map((item) => item.id)).toEqual(["q1", "q2"]);
    expect(useDockedQuestionAgents.getState().counts).toEqual({});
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
