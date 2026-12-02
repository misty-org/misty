import { beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ setMode: vi.fn(), submit: vi.fn() }));
vi.mock("./state/local_conversation", () => ({
  newLocalConversation: (title: string, _space: unknown, agentId: string) => ({
    id: "new-chat",
    title,
    agentId,
    messages: [],
  }),
}));
vi.mock("@/features/agents/plans/store", () => ({
  useCollaborationStore: { getState: () => ({ setMode: m.setMode }) },
}));
vi.mock("./state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({})) };
});

import { startRun } from "./start_run";
import { useMistyStore } from "./state/use_misty_store";

type State = Record<string, unknown>;
const store = useMistyStore as unknown as { setState(s: State): void; getState(): State };

const input = {
  agentId: "a1",
  title: "Fix the build",
  prompt: "Fix it",
  mode: "act" as const,
  background: false,
};

beforeEach(() => {
  m.setMode.mockReset().mockResolvedValue(undefined);
  m.submit
    .mockReset()
    .mockImplementation(
      async (
        _prompt: string,
        _a: unknown,
        _b: unknown,
        _c: unknown,
        target: { conversationId: string },
      ) => {
        store.setState({ invocationConversationId: target.conversationId, invocationId: "run-1" });
      },
    );
  store.setState({
    conversations: [],
    working: false,
    selectedAgentId: "old-agent",
    activeConversationId: "old-chat",
    invocationConversationId: undefined,
    invocationId: undefined,
    error: null,
    submitAnswer: m.submit,
  });
});

describe("startRun", () => {
  it("starts a run in a new chat for the agent", async () => {
    const result = await startRun(input);
    expect(result).toEqual({ conversationId: "new-chat", started: true, error: undefined });
    expect((store.getState().conversations as { id: string }[])[0]!.id).toBe("new-chat");
    expect(store.getState().selectedAgentId).toBe("a1");
    const [prompt, , , , target, options] = m.submit.mock.calls[0]!;
    expect(prompt).toBe("Fix it");
    expect(target).toEqual({ conversationId: "new-chat", context: [] });
    expect(options).toMatchObject({ executionMode: "user", collaborationMode: "act" });
    expect(options.permissionMode).toBeUndefined();
  });

  it("teaches in a new chat and runs in the background without moving the window", async () => {
    const result = await startRun({ ...input, mode: "teach", background: true });
    expect(m.setMode).toHaveBeenCalledWith("new-chat", "teach");
    expect(m.submit.mock.calls[0]![5]).toMatchObject({
      permissionMode: "auto",
      collaborationMode: "teach",
    });
    expect(store.getState()).toMatchObject({
      selectedAgentId: "old-agent",
      activeConversationId: "old-chat",
    });
    expect(result.started).toBe(true);
  });

  it("does nothing while another run works", async () => {
    store.setState({ working: true });
    expect(await startRun({ ...input, conversationId: "c9" })).toEqual({
      conversationId: "c9",
      started: false,
    });
    expect(m.submit).not.toHaveBeenCalled();
  });

  it("says why a run didn't start", async () => {
    m.submit.mockRejectedValueOnce(new Error("Engine is busy"));
    expect(await startRun({ ...input, conversationId: "c1", stay: true })).toEqual({
      conversationId: "c1",
      started: false,
      error: "Engine is busy",
    });
    expect(store.getState().activeConversationId).toBe("old-chat");
    m.submit.mockRejectedValueOnce("odd");
    expect((await startRun({ ...input, conversationId: "c1" })).error).toBe(
      "Misty could not start this run.",
    );
    m.submit.mockImplementationOnce(async () => store.setState({ error: "Sign in first" }));
    expect(await startRun({ ...input, conversationId: "c2" })).toEqual({
      conversationId: "c2",
      started: false,
      error: "Sign in first",
    });
  });
});
