import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";
import type * as ThreadRewind from "./thread_rewind";

const turns = vi.hoisted(() => ({ load: vi.fn(), rewind: vi.fn() }));
const store = vi.hoisted(() => ({
  working: false,
  rewindConversation: vi.fn(),
  setMessageLedger: vi.fn(),
}));
vi.mock("./thread_rewind", async (original) => ({
  ...(await original<typeof ThreadRewind>()),
  loadThreadTurns: turns.load,
  rewindThread: turns.rewind,
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: { getState: () => store },
}));

import { useConversationTurnActions } from "./use_conversation_turn_actions";

const conversation = {
  id: "chat",
  messages: [
    { id: "u1", role: "user", mode: "ask", content: "Make a plan", createdAt: "" },
    {
      id: "a1",
      role: "assistant",
      mode: "ask",
      content: "Plan",
      createdAt: "",
      invocationId: "run-1",
    },
    { id: "u2", role: "user", mode: "ask", content: "Fix it", createdAt: "" },
    {
      id: "a2",
      role: "assistant",
      mode: "ask",
      content: "Done",
      createdAt: "",
      invocationId: "run-2",
    },
  ],
} as unknown as GlobalAiConversation;

const recorded = {
  current: 2,
  turns: [
    { n: 1, runId: "run-1", files: [], artifacts: 0 },
    { n: 2, runId: "run-2", files: ["a.ts"], artifacts: 0 },
  ],
};

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  store.working = false;
});

describe("resuming a task list past later turns", () => {
  it("rewinds the thread to the kept turn, then resumes", async () => {
    turns.load.mockResolvedValue(recorded);
    turns.rewind.mockResolvedValue(undefined);
    const send = vi.fn();
    const view = renderHook(() => useConversationTurnActions(conversation, send));
    act(() => view.result.current.resumeLedger("a1", []));
    await waitFor(() => expect(send).toHaveBeenCalledWith(expect.any(String), true));
    expect(turns.rewind).toHaveBeenCalledWith("chat", 1);
    expect(store.rewindConversation).toHaveBeenCalledWith("chat", "u2");
  });

  it("stops before resuming when the thread can't be rewound", async () => {
    turns.load.mockResolvedValue(recorded);
    turns.rewind.mockRejectedValue(new Error("This thread is in the middle of a turn."));
    const send = vi.fn();
    const reportError = vi.fn();
    const view = renderHook(() => useConversationTurnActions(conversation, send, reportError));
    act(() => view.result.current.resumeLedger("a1", []));
    await waitFor(() =>
      expect(reportError).toHaveBeenCalledWith("This thread is in the middle of a turn."),
    );
    expect(send).not.toHaveBeenCalled();
    expect(store.rewindConversation).not.toHaveBeenCalled();
  });

  it("only drops the messages when no turn was recorded", async () => {
    turns.load.mockResolvedValue(null);
    const send = vi.fn();
    const view = renderHook(() => useConversationTurnActions(conversation, send));
    act(() => view.result.current.resumeLedger("a1", []));
    await waitFor(() => expect(send).toHaveBeenCalled());
    expect(turns.rewind).not.toHaveBeenCalled();
    expect(store.rewindConversation).toHaveBeenCalledWith("chat", "u2");
  });
});
