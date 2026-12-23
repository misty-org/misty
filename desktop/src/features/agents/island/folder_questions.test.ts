import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  attention: vi.fn(async () => undefined),
  tell: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  account: "ana",
  changed: undefined as undefined | (() => void),
}));

vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.invoke }));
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
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/features/account/core", () => ({
  useUserStore: { subscribe: (listener: () => void) => (mocks.changed = listener) },
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => mocks.account,
  startTellingNativeTheAccount: () => mocks.tell(mocks.listeners.size),
}));

const { answerFolderQuestion, folderQuestionText, listenForFolderQuestions, useFolderQuestion } =
  await import("./folder_questions");

const question = {
  id: "q1",
  agentId: "a1",
  place: "Documents › Budget",
  path: "/Users/ana/Documents/Budget",
  change: false,
  computer: null as string | null,
  once: true,
};
const shown = () => useFolderQuestion.getState().question?.id;
const hear = (name: string, payload: unknown) => mocks.listeners.get(name)?.({ payload });

beforeEach(() => {
  mocks.invoke.mockReset().mockResolvedValue(null);
  useFolderQuestion.setState({ question: null });
});

describe("folder questions", () => {
  it("says who wants what, and where", () => {
    expect(folderQuestionText(question, "Atlas")).toBe(
      "Atlas wants to read files in Documents › Budget.",
    );
    expect(folderQuestionText({ ...question, change: true, computer: "Studio" }, "Atlas")).toBe(
      "Atlas wants to change files in Documents › Budget on Studio.",
    );
  });

  it("listens before Misty learns whose window it is, and follows what it sends", async () => {
    listenForFolderQuestions();
    await vi.waitFor(() => expect(mocks.tell).toHaveBeenCalledWith(2));
    hear("misty://agent-folder-question", question);
    hear("misty://agent-folder-question", question);
    expect(shown()).toBe("q1");
    expect(mocks.attention).toHaveBeenCalledTimes(1);
    hear("misty://agent-folder-question-closed", { id: "older" });
    expect(shown()).toBe("q1");
    hear("misty://agent-folder-question-closed", { id: "q1" });
    expect(shown()).toBeUndefined();
  });

  it("puts a question away when someone else signs in", () => {
    useFolderQuestion.setState({ question });
    mocks.changed?.();
    expect(shown()).toBe("q1");
    mocks.account = "ben";
    mocks.changed?.();
    expect(shown()).toBeUndefined();
  });

  it("closes the question once the answer is kept", async () => {
    useFolderQuestion.setState({ question });
    await answerFolderQuestion("q1", "once");
    expect(mocks.invoke).toHaveBeenCalledWith("agent_folder_answer", { id: "q1", said: "once" });
    expect(shown()).toBeUndefined();
  });

  it("shows what is open now when an answer fails", async () => {
    useFolderQuestion.setState({ question });
    mocks.invoke.mockImplementation(async (name: string) => {
      if (name === "agent_folder_answer") throw "That question is closed. Nothing was done.";
      return { ...question, id: "q2" };
    });
    await expect(answerFolderQuestion("q1", "allow")).rejects.toContain("closed");
    expect(shown()).toBe("q2");
    mocks.invoke.mockRejectedValue("gone");
    await expect(answerFolderQuestion("q2", "allow")).rejects.toBe("gone");
    expect(shown()).toBeUndefined();
  });
});
