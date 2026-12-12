import { describe, expect, it } from "vitest";
import type { EngineOutput, Item } from "@/features/agents/turns/turn_item_types";
import { byteSize } from "./thread_body";
import type { TurnBody } from "./thread_types";
import {
  fitTurnBody,
  frameLimit,
  liveParts,
  packLiveFrames,
  turnBudget,
  type LiveFrame,
} from "./turn_frames";

const base = (id: string, type: Item["type"]) => ({
  id,
  threadId: "thread_1b2c3d4e-0000-4000-8000-000000000000",
  turnId: "run_1b2c3d4e-0000-4000-8000-000000000000",
  ordinal: 1,
  status: "running" as const,
  type,
});

const command = (id: string, output: string) =>
  ({
    ...base(id, "command"),
    command: "npm test",
    output,
    outputTruncated: false,
    failedOutput: false,
  }) as Item;

const upsert = (data: Item): EngineOutput => ({ type: "item_upserted", data }) as EngineOutput;
const delta = (itemId: string, field: "output" | "reasoning", chunk: string): EngineOutput =>
  ({ type: "item_delta", data: { itemId, field, chunk } }) as EngineOutput;

const empty = (): LiveFrame => ({
  v: 2,
  invocationId: "run_1b2c3d4e-0000-4000-8000-000000000000",
  createdAt: "2026-12-11T12:00:00.000Z",
  events: [],
  upserts: [],
  deltas: [],
});

const wire = (event: LiveFrame, seq: number) => ({
  type: "agent_turn_event",
  thread_id: "thread_1b2c3d4e-0000-4000-8000-000000000000",
  turn_nonce: "turn_1b2c3d4e-0000-4000-8000-000000000000",
  event: { ...event, seq },
});

describe("a running turn's live frames", () => {
  it("each fit what the Space takes, however much the turn did at once", () => {
    const outputs: EngineOutput[] = [];
    for (let index = 0; index < 40; index += 1) {
      outputs.push(upsert(command(`item:${index}`, "é".repeat(5_000 + index * 997))));
      outputs.push(delta(`item:${index}`, "output", "x".repeat(3_000 + index * 1_301)));
      outputs.push(delta(`item:${index}`, "reasoning", "y".repeat(index * 211)));
    }
    const parts = liveParts([], outputs, true);
    const frames = packLiveFrames(parts, empty);
    expect(frames.length).toBeGreaterThan(1);
    frames.forEach((frame, index) => {
      expect(byteSize(frame)).toBeLessThanOrEqual(frameLimit);
      expect(byteSize(wire(frame, 1_000_000 + index))).toBeLessThanOrEqual(frameLimit);
    });
    const carried = frames.flatMap((frame) => [...frame.upserts, ...frame.deltas]);
    expect(carried).toHaveLength(parts.length);
  });

  it("sends a part that fills a frame on its own, and packs small ones together", () => {
    const parts = liveParts(
      [],
      [
        upsert(command("big", "z".repeat(13_200))),
        upsert(command("a", "ok")),
        upsert(command("b", "ok")),
      ],
      true,
    );
    const frames = packLiveFrames(parts, empty);
    expect(frames).toHaveLength(2);
    expect(frames[0]!.upserts.map((item) => item.id)).toEqual(["big"]);
    expect(frames[1]!.upserts.map((item) => item.id)).toEqual(["a", "b"]);
    expect(byteSize(wire(frames[0]!, 1))).toBeLessThanOrEqual(frameLimit);
  });

  it("keeps the latest lines of a long command's output, as the runner sees them", () => {
    const output = `${"old line\n".repeat(5_000)}the newest line`;
    const [part] = liveParts([], [upsert(command("long", output))], true);
    const item = part!.value as Extract<Item, { type: "command" }>;
    expect(item.output?.endsWith("the newest line")).toBe(true);
    expect(item.outputTruncated).toBe(true);
    const [grown] = liveParts([], [delta("long", "output", `${"a".repeat(40_000)}tail`)], true);
    expect((grown!.value as { chunk: string }).chunk.endsWith("tail")).toBe(true);
  });

  it("never relays answer text as it grows", () => {
    const parts = liveParts(
      [],
      [{ type: "item_delta", data: { itemId: "m", field: "text", chunk: "hi" } } as EngineOutput],
      true,
    );
    expect(parts).toEqual([]);
  });
});

describe("a stored turn", () => {
  const huge = (chars: number) => "q".repeat(chars);
  const body = (chars: number): TurnBody =>
    ({
      v: 2,
      invocationId: "run",
      liveSeq: 4,
      done: true,
      message: {
        role: "assistant",
        mode: "ask",
        content: huge(chars),
        createdAt: "2026-12-11T12:00:00.000Z",
        reasoning: huge(chars),
        progress: [],
      },
      items: [
        { ...base("answer", "assistant_message"), text: huge(chars) },
        { ...base("why", "reasoning"), text: huge(chars) },
        {
          ...base("edit", "file_change"),
          path: "a.ts",
          changes: [{ path: "a.ts", diff: huge(chars) }],
          diff: huge(chars),
        },
        { ...base("helper", "subagent"), subagentId: "s", prompt: "p", result: huge(chars) },
        command("cmd", huge(chars)),
      ],
    }) as unknown as TurnBody;

  it("always fits what the Space stores, keeping the answer first", () => {
    const fitted = fitTurnBody(body(1_000_000));
    expect(byteSize(fitted)).toBeLessThanOrEqual(turnBudget);
    expect(fitted.items.some((item) => item.id === "answer")).toBe(true);
  });

  it("falls back to the answer alone when nothing else fits", () => {
    const crowded = body(30_000);
    for (let index = 0; index < 500; index += 1)
      crowded.items.push({ ...base(`why:${index}`, "reasoning"), text: huge(300) } as Item);
    const fitted = fitTurnBody(crowded, 20_000);
    expect(byteSize(fitted)).toBeLessThanOrEqual(20_000);
    expect(fitted.items.map((item) => item.id)).toEqual(["answer"]);
    expect(fitted.message.content.length).toBeGreaterThan(0);
  });

  it("is stored whole when it fits", () => {
    const small = body(10);
    expect(fitTurnBody(small)).toBe(small);
  });
});
