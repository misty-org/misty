import { act } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ startRun: vi.fn(), apiRequest: vi.fn() }));

vi.mock("@/api/client", () => ({ apiRequest: mocks.apiRequest }));
vi.mock("@/features/agents/conversations/start_run", () => ({ startRun: mocks.startRun }));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[], working: false })) };
});

const { useMistyStore } = await import("@/features/agents/conversations/state/use_misty_store");
const { draftPickUp, sendPickUp } = await import("./pick_up");

const reply = (id: string, content: string, state = "completed") => ({
  id,
  role: "assistant",
  content,
  state,
});
const chat = (messages: unknown[], agentId = "a1") => ({
  id: "c1",
  title: "Prices",
  agentId,
  messages,
});
const setChat = (messages: unknown[], working = false) =>
  useMistyStore.setState({ conversations: [chat(messages)], working } as never);

beforeEach(() => {
  mocks.startRun.mockReset().mockResolvedValue({ started: true });
  mocks.apiRequest.mockReset().mockResolvedValue({ id: "note-1" });
  setChat([reply("old", "Earlier answer")]);
});

describe("drafting a pick-up note", () => {
  it("asks the chat's agent and resolves with its finished note, reporting progress", async () => {
    const progress: string[] = [];
    const drafting = draftPickUp("c1", (text) => progress.push(text));
    await act(async () => undefined);
    expect(mocks.startRun).toHaveBeenCalledWith(
      expect.objectContaining({ agentId: "a1", conversationId: "c1", mode: "act", stay: true }),
    );
    act(() => setChat([reply("old", "Earlier answer"), reply("new", " ## Done ", "running")]));
    act(() =>
      setChat([reply("old", "Earlier answer"), reply("new", "## Done\nAll", "completed")], true),
    );
    act(() => setChat([reply("old", "Earlier answer"), reply("new", "## Done\nAll", "completed")]));
    await expect(drafting).resolves.toBe("## Done\nAll");
    expect(progress).toEqual(["## Done"]);
  });

  it("fails when the agent writes no note", async () => {
    const drafting = draftPickUp("c1");
    await act(async () => undefined);
    act(() => setChat([reply("old", "Earlier answer"), reply("new", "", "failed")]));
    await expect(drafting).rejects.toThrow("The agent didn't write a note. Try again.");
  });

  it("gives up after three minutes", async () => {
    vi.useFakeTimers();
    try {
      const drafting = draftPickUp("c1");
      const caught = drafting.catch((error: Error) => error.message);
      await vi.advanceTimersByTimeAsync(3 * 60 * 1000);
      await expect(caught).resolves.toBe("The agent took too long. Try again.");
    } finally {
      vi.useRealTimers();
    }
  });

  it("refuses a chat with no agent, a busy chat or a run that won't start", async () => {
    useMistyStore.setState({ conversations: [chat([], "")], working: false } as never);
    await expect(draftPickUp("c1")).rejects.toThrow("This chat has no agent to ask.");
    setChat([], true);
    await expect(draftPickUp("c1")).rejects.toThrow("Wait for the agent to finish first.");
    setChat([]);
    mocks.startRun.mockResolvedValueOnce({ started: false, error: "No engine" });
    await expect(draftPickUp("c1")).rejects.toThrow("No engine");
    mocks.startRun.mockResolvedValueOnce({ started: false });
    await expect(draftPickUp("c1")).rejects.toThrow("The agent couldn't start.");
  });

  it("sends the note to the Space's notes", async () => {
    await expect(sendPickUp("space 1", "Pick up: Prices", "## Done")).resolves.toEqual({
      id: "note-1",
    });
    expect(mocks.apiRequest).toHaveBeenCalledWith("/spaces/space%201/notes", {
      method: "POST",
      body: JSON.stringify({ title: "Pick up: Prices", markdown: "## Done" }),
    });
  });
});
