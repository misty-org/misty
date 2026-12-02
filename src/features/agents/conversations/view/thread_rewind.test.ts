import { beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ invoke: vi.fn(), rewindConversation: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: m.invoke }));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return {
    useMistyStore: create(() => ({
      conversations: [] as unknown[],
      rewindConversation: m.rewindConversation,
    })),
  };
});

import {
  dropRewoundTurns,
  forwardThread,
  keptMessages,
  loadThreadTurns,
  rewindThread,
  rewound,
  rewoundConversation,
  turnOfRun,
  useThreadTurns,
} from "./thread_rewind";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";

const messages = [
  { id: "u1", role: "user", content: "a" },
  { id: "a1", role: "assistant", content: "A", invocationId: "r1" },
  { id: "u2", role: "user", content: "b" },
  { id: "u2b", role: "user", content: "b2" },
  { id: "a2", role: "assistant", content: "B", invocationId: "r2" },
] as never[];

const turns = (current: number) => ({
  current,
  turns: [
    { n: 1, runId: "r1", files: ["a.ts"], artifacts: 0 },
    { n: 2, runId: "r2", files: [], artifacts: 1 },
  ],
});

beforeEach(() => {
  useThreadTurns.setState({ byThread: {}, moving: {} });
  m.invoke.mockReset();
  m.rewindConversation.mockReset();
});

describe("thread rewind", () => {
  it("knows when a thread is rewound", () => {
    expect(rewound(undefined)).toBe(false);
    expect(rewound(turns(2))).toBe(false);
    expect(rewound(turns(1))).toBe(true);
  });

  it("keeps the messages up to the turn rewound to, dropping the questions that led past it", () => {
    expect(keptMessages(messages, undefined)).toBe(messages);
    expect(keptMessages(messages, turns(2))).toBe(messages);
    expect(keptMessages(messages, turns(1)).map((m: { id: string }) => m.id)).toEqual(["u1", "a1"]);
    expect(
      keptMessages(messages, {
        current: 0,
        turns: [{ n: 3, runId: "rx", files: [], artifacts: 0 }],
      }),
    ).toBe(messages);
  });

  it("loads a thread's turns and finds the turn of a run", async () => {
    m.invoke.mockResolvedValue(turns(2));
    await loadThreadTurns("c1");
    expect(m.invoke).toHaveBeenCalledWith("thread_turns", { conversationId: "c1" });
    expect(turnOfRun("c1", "r2")?.n).toBe(2);
    expect(turnOfRun("c1", undefined)).toBeUndefined();
    m.invoke.mockRejectedValue(new Error("no"));
    expect(await loadThreadTurns("c1")).toBeNull();
    expect(turnOfRun("c1", "r1")?.n).toBe(1);
  });

  it("rewinds and moves forward one move at a time", async () => {
    useThreadTurns.setState({ byThread: { c1: turns(2) }, moving: {} });
    let finish: (value: unknown) => void = () => undefined;
    m.invoke.mockImplementation((command: string) =>
      command === "thread_rewind"
        ? new Promise((resolve) => (finish = resolve))
        : Promise.resolve(turns(1)),
    );
    const first = rewindThread("c1", 1);
    expect(useThreadTurns.getState().moving.c1).toBe(true);
    await rewindThread("c1", 1);
    finish({ current: 1 });
    await first;
    expect(m.invoke.mock.calls.filter(([command]) => command === "thread_rewind")).toHaveLength(1);
    expect(useThreadTurns.getState().byThread.c1!.current).toBe(1);
    expect(useThreadTurns.getState().moving.c1).toBe(false);
    m.invoke.mockImplementation(async (command: string) =>
      command === "thread_forward" ? { current: 2 } : null,
    );
    await forwardThread("c1", 2);
    expect(m.invoke).toHaveBeenCalledWith("thread_forward", { conversationId: "c1", toTurn: 2 });
    expect(useThreadTurns.getState().byThread.c1!.current).toBe(2);
  });

  it("clears the moving mark when a move fails", async () => {
    m.invoke.mockRejectedValue(new Error("busy"));
    await expect(rewindThread("c2", 1)).rejects.toThrow("busy");
    expect(useThreadTurns.getState().moving.c2).toBe(false);
  });

  it("shows a rewound conversation without the later turns", () => {
    const conversation = { id: "c1", messages } as never;
    expect(rewoundConversation(undefined)).toBeUndefined();
    expect(rewoundConversation(conversation)).toBe(conversation);
    useThreadTurns.setState({ byThread: { c1: turns(1) }, moving: {} });
    expect((rewoundConversation(conversation) as { messages: unknown[] }).messages).toHaveLength(2);
  });

  it("drops the rewound turns for good once the person moves on", async () => {
    (useMistyStore as unknown as { setState(s: object): void }).setState({
      conversations: [{ id: "c1", messages }],
    });
    await dropRewoundTurns("c1");
    expect(m.rewindConversation).not.toHaveBeenCalled();
    useThreadTurns.setState({ byThread: { c1: turns(1), c9: turns(1) }, moving: {} });
    await dropRewoundTurns("c9");
    expect(m.rewindConversation).not.toHaveBeenCalled();
    await dropRewoundTurns("c1");
    expect(m.rewindConversation).toHaveBeenCalledWith("c1", "u2");
    expect(useThreadTurns.getState().byThread.c1!.turns.map((turn) => turn.n)).toEqual([1]);
  });
});
