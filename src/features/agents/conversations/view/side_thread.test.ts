import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  messagesPage: vi.fn(),
  submit: vi.fn(),
}));

vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "acct" }));
vi.mock("@/features/agents/conversations/state/local_chats", () => ({
  localChats: { messagesPage: mocks.messagesPage },
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create: make } = await import("zustand");
  return { useMistyStore: make(() => ({ accountId: "acct", conversations: [] as unknown[] })) };
});
vi.mock("@/features/agents/tutor/cursor/companion_state", () => ({
  useCompanionState: { getState: () => ({ presentation: "shown" }) },
}));
vi.mock("./conversation_send", () => ({ submitWorkspaceMessage: mocks.submit }));

import { branchTurns, createThreadFrom, sideThreadKey, useSideThread } from "./side_thread";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";

type Message = {
  id: string;
  role: "user" | "assistant";
  content: string;
  state?: string;
  invocationId?: string;
  activity?: string;
};

const source = (messages: Message[], extra: Record<string, unknown> = {}) => ({
  id: "c1",
  title: "Pricing",
  createdAt: "2026-01-01",
  updatedAt: "2026-01-01",
  messages,
  pinnedAt: "2026-01-02",
  ...extra,
});

const setChats = (chats: unknown[]) =>
  (useMistyStore as unknown as { setState: (s: object) => void }).setState({
    accountId: "acct",
    conversations: chats,
  });

const chats = () =>
  (
    useMistyStore as unknown as { getState: () => { conversations: ReturnType<typeof source>[] } }
  ).getState().conversations;

beforeEach(() => {
  mocks.invoke.mockReset().mockResolvedValue(undefined);
  mocks.messagesPage.mockReset();
  mocks.submit.mockReset().mockResolvedValue(undefined);
  useSideThread.setState({ open: null });
});

describe("side threads", () => {
  it("keys helpers and threads apart", () => {
    expect(sideThreadKey(null)).toBe("");
    expect(
      sideThreadKey({ kind: "helper", conversationId: "c", messageId: "m", helperId: "h" }),
    ).toBe("helper:m:h");
    expect(sideThreadKey({ kind: "thread", conversationId: "c", threadId: "t" })).toBe("thread:t");
  });

  it("counts the turns that ran", () => {
    expect(
      branchTurns([
        { id: "1", role: "user", content: "" },
        { id: "2", role: "assistant", content: "", invocationId: "r" },
        { id: "3", role: "assistant", content: "" },
      ] as never),
    ).toBe(1);
  });

  it("opens and closes", () => {
    useSideThread.getState().show({ kind: "thread", conversationId: "c", threadId: "t" });
    expect(useSideThread.getState().open).toMatchObject({ threadId: "t" });
    useSideThread.getState().close();
    expect(useSideThread.getState().open).toBeNull();
  });

  it("branches a thread up to a reply, loading older pages, and asks the new question there", async () => {
    mocks.messagesPage
      .mockResolvedValueOnce({
        messages: [{ id: "o2", role: "assistant", content: "older", invocationId: "r0" }],
        beforeSeq: 1,
        hasOlder: true,
      })
      .mockResolvedValueOnce({
        messages: [{ id: "o1", role: "user", content: "oldest" }],
        beforeSeq: undefined,
        hasOlder: false,
      });
    setChats([
      source(
        [
          { id: "u1", role: "user", content: "hi" },
          { id: "a1", role: "assistant", content: "hello", invocationId: "r1", activity: "x" },
          { id: "a2", role: "assistant", content: "", state: "streaming" },
        ],
        { hasOlderMessages: true, messageBeforeSeq: 5 },
      ),
    ]);
    await createThreadFrom("c1", "a1", "  and then?  ");
    expect(mocks.messagesPage).toHaveBeenCalledWith("acct", "c1", 5);
    const thread = chats()[0]!;
    expect(thread.id).not.toBe("c1");
    expect(thread.title).toBe("Pricing (thread)");
    expect(thread.pinnedAt).toBeUndefined();
    expect(thread.messages.map((m) => m.id)).toEqual(["o1", "o2", "u1", "a1"]);
    expect(thread.messages[3]).not.toHaveProperty("activity");
    expect(mocks.invoke).toHaveBeenCalledWith("thread_branch", {
      account: "acct",
      conversation: "c1",
      thread: thread.id,
      turn: 2,
    });
    expect(useSideThread.getState().open).toEqual({
      kind: "thread",
      conversationId: "c1",
      threadId: thread.id,
    });
    expect(mocks.submit).toHaveBeenCalledWith("and then?", [], thread.id, false, "shown");
  });

  it("asks a person's message again in a thread that stops before it", async () => {
    setChats([
      source([
        { id: "u1", role: "user", content: "first" },
        { id: "a1", role: "assistant", content: "ok", invocationId: "r1" },
        { id: "u2", role: "user", content: " try again " },
      ]),
    ]);
    mocks.invoke.mockRejectedValue(new Error("native down"));
    await createThreadFrom("c1", "u2");
    const thread = chats()[0]!;
    expect(thread.messages.map((m) => m.id)).toEqual(["u1", "a1"]);
    expect(mocks.submit).toHaveBeenCalledWith("try again", [], thread.id, false, "shown");
  });

  it("branches a reply without asking anything, and does nothing for an unknown chat or message", async () => {
    setChats([source([{ id: "a1", role: "assistant", content: "ok" }])]);
    await createThreadFrom("missing", "a1");
    await createThreadFrom("c1", "missing");
    expect(chats()).toHaveLength(1);
    await createThreadFrom("c1", "a1");
    expect(chats()).toHaveLength(2);
    expect(mocks.submit).not.toHaveBeenCalled();
  });
});
