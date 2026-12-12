import { describe, expect, it } from "vitest";
import { liveEvents, readLiveBody, readTurnBody } from "./turn_body";

describe("a stored turn's body", () => {
  it("reads an old v1 body as v2 with its steps as items", () => {
    const body = readTurnBody(
      {
        v: 1,
        invocationId: "run1",
        message: {
          role: "assistant",
          mode: "ask",
          content: "All done.",
          createdAt: "2026-12-11T10:00:00Z",
          state: "completed",
          progress: [{ type: "tool", id: "toolu_1", name: "Bash", state: "completed" }],
        },
        liveSeq: 4,
        done: true,
      },
      "thread",
    );
    expect(body?.v).toBe(2);
    expect(body?.items.map((item) => item.type)).toEqual(["tool", "assistant_message"]);
    expect(body?.items[0]).toMatchObject({ threadId: "thread", turnId: "run1", name: "Bash" });
  });

  it("reads a v2 body and gives its message the steps its items hold", () => {
    const body = readTurnBody(
      {
        v: 2,
        invocationId: "run2",
        message: { role: "assistant", mode: "ask", content: "", createdAt: "", state: "completed" },
        items: [
          {
            id: "i1",
            threadId: "thread",
            turnId: "run2",
            ordinal: 0,
            status: "completed",
            type: "tool",
            name: "Read",
            input: { file_path: "a.md" },
            pictures: [],
          },
        ],
        liveSeq: 0,
        done: true,
      },
      "thread",
    );
    expect(body?.message.progress).toEqual([
      expect.objectContaining({ type: "tool", name: "Read", args: { file_path: "a.md" } }),
    ]);
  });

  it("refuses what isn't a turn", () => {
    expect(readTurnBody(null, "thread")).toBeNull();
    expect(readTurnBody({ v: 3, message: {} }, "thread")).toBeNull();
  });
});

describe("a live batch", () => {
  it("reads a v1 batch with no items and a v2 batch with them", () => {
    expect(
      readLiveBody({ v: 1, seq: 1, invocationId: "r", createdAt: "", events: [] }),
    ).toMatchObject({ v: 2, upserts: [], deltas: [] });
    expect(
      readLiveBody({
        v: 2,
        seq: 2,
        invocationId: "r",
        createdAt: "",
        events: [],
        upserts: [{ id: "x" }],
        deltas: [],
      })?.upserts,
    ).toHaveLength(1);
    expect(readLiveBody({ v: 2 })).toBeNull();
  });

  it("leaves out events the items already carry once a run sends items", () => {
    const events = [
      { type: "response.delta", delta: "hi" },
      { type: "tool.started", toolCallId: "t", name: "Bash" },
      { type: "engine.items", output: { type: "background_work", data: { pending: 0 } } },
      { type: "invocation.completed", state: "completed" },
    ] as unknown as Parameters<typeof liveEvents>[0];
    expect(liveEvents(events, true).map((event) => event.type)).toEqual([
      "response.delta",
      "invocation.completed",
    ]);
    expect(liveEvents(events, false).map((event) => event.type)).toEqual([
      "response.delta",
      "tool.started",
      "invocation.completed",
    ]);
  });
});
