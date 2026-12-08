import { beforeEach, describe, expect, it } from "vitest";
import { keptMessages, rewound, useThreadTurns } from "./thread_rewind";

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
});
