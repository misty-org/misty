import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  open: vi.fn(),
  entries: vi.fn(),
}));

vi.mock("@/features/agents/conversations/state/local_conversation", () => ({
  newLocalConversation: (title: string, spaceId: string, agentId: string) => ({
    id: "chat-new",
    title,
    spaceId,
    agentId,
    messages: [],
    updatedAt: "2026-11-30T00:00:00Z",
  }),
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[] })) };
});
vi.mock("@/features/agents/tutor/cursor/tutor_handoff", () => ({ openAgentThread: mocks.open }));
vi.mock("./shared_threads", () => ({ sharedThreadsAPI: { entries: mocks.entries } }));

const { useMistyStore } = await import("@/features/agents/conversations/state/use_misty_store");
const { continuationNote, continuationOf, continueThread } = await import("./continuation");
type Thread = Parameters<typeof continueThread>[1];

const thread: Thread = {
  id: "th1",
  space_id: "s1",
  agent_id: "agent-1",
  owner_user_id: "u1",
  owner_name: "Ana",
  title: "Pricing audit",
  state: "resting",
  continued_from: null,
  entries: 3,
  created_at: "",
  updated_at: "",
};

beforeEach(() => {
  localStorage.clear();
  useMistyStore.setState({ conversations: [{ id: "old", messages: [] }] } as never);
  mocks.open.mockClear();
  mocks.entries.mockReset();
});

describe("continuing a shared thread", () => {
  it("starts a chat of the person's own, remembers where it came from and opens it", () => {
    const id = continueThread("s1", thread);
    expect(id).toBe("chat-new");
    const ids = (useMistyStore.getState().conversations as Array<{ id: string }>).map((c) => c.id);
    expect(ids).toEqual(["chat-new", "old"]);
    expect(continuationOf("chat-new")).toEqual({
      spaceId: "s1",
      threadId: "th1",
      ownerName: "Ana",
      title: "Pricing audit",
    });
    expect(mocks.open).toHaveBeenCalledWith("agent-1", "chat-new");
  });

  it("tells the first run what happened in the thread it continues", async () => {
    continueThread("s1", thread);
    mocks.entries.mockResolvedValue([
      { kind: "ask", body: "Check the prices" },
      { kind: "step", body: "Read pricing.md" },
      { kind: "reply", body: "Two are wrong" },
      { kind: "output", body: "report.pdf" },
    ]);
    const note = await continuationNote("chat-new");
    expect(mocks.entries).toHaveBeenCalledWith("s1", "th1");
    expect(note).toContain(`continues Ana's thread "Pricing audit"`);
    expect(note).toContain("Ana asked: Check the prices");
    expect(note).toContain("You answered: Two are wrong");
    expect(note).toContain("Files it made in the Space:\nreport.pdf");
    expect(note).not.toContain("Read pricing.md");
  });

  it("keeps only the latest part of a long thread and survives a failed read", async () => {
    continueThread("s1", { ...thread, owner_name: "" });
    mocks.entries.mockResolvedValue([{ kind: "reply", body: "x".repeat(20_000) }]);
    const note = await continuationNote("chat-new");
    expect(note).toContain("another member's thread");
    expect(note).not.toContain("You answered");
    mocks.entries.mockRejectedValue(new Error("offline"));
    await expect(continuationNote("chat-new")).resolves.toContain("What happened there:");
  });

  it("says nothing for a chat that continues nothing or has already been answered", async () => {
    await expect(continuationNote("old")).resolves.toBe("");
    continueThread("s1", thread);
    useMistyStore.setState({
      conversations: [{ id: "chat-new", messages: [{ role: "assistant" }] }],
    } as never);
    await expect(continuationNote("chat-new")).resolves.toBe("");
    expect(mocks.entries).not.toHaveBeenCalled();
  });

  it("reads nothing from storage that isn't JSON", () => {
    localStorage.setItem("misty:thread-continuations", "{broken");
    expect(continuationOf("chat-new")).toBeUndefined();
  });
});
