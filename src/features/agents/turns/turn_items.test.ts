import { describe, expect, it } from "vitest";
import { byteSize } from "@/features/agents/channel-threads/thread_body";
import type { EngineOutput, Item, ItemDelta } from "./turn_item_types";
import {
  applyOutput,
  changedFiles,
  coalesceOutputs,
  emptyTurnItems,
  fitItem,
  helpersOf,
  itemList,
  itemsFromV1,
  itemsToProgress,
  reasoningOf,
  todosOf,
  turnSegments,
  waitingApprovals,
} from "./turn_items";

const base = (id: string, ordinal: number, status: Item["status"] = "completed") => ({
  id,
  threadId: "thread",
  turnId: "run1",
  ordinal,
  status,
});

const text = (id: string, ordinal: number, value: string, streaming = false): Item => ({
  ...base(id, ordinal, streaming ? "running" : "completed"),
  type: "assistant_message",
  text: value,
  streaming,
});

const command = (id: string, ordinal: number, status: Item["status"], output = ""): Item => ({
  ...base(id, ordinal, status),
  native: { strength: "strong", id: `toolu_${id}` },
  title: "Count the files",
  type: "command",
  command: "ls | wc -l",
  output,
  outputTruncated: false,
  failedOutput: false,
});

const upsert = (item: Item): EngineOutput => ({ type: "item_upserted", data: item });
const delta = (
  itemId: string,
  chunk: string,
  field: ItemDelta["field"] = "text",
): EngineOutput => ({
  type: "item_delta",
  data: { itemId, field, chunk },
});

describe("a turn's items", () => {
  it("upserts by id in order of first appearance and grows by deltas until the next upsert", () => {
    let state = emptyTurnItems();
    for (const output of [
      upsert(text("a", 0, "Hel", true)),
      delta("a", "lo"),
      upsert(command("b", 1, "running")),
      delta("b", "4\n", "output"),
      upsert(text("a", 0, "Hello there")),
    ])
      state = applyOutput(state, output);
    const items = itemList(state);
    expect(items.map((item) => item.id)).toEqual(["a", "b"]);
    expect(items[0]).toMatchObject({ type: "assistant_message", text: "Hello there" });
    expect(items[1]).toMatchObject({ type: "command", output: "4\n" });
  });

  it("keeps the turn's usage and limits and notes its end", () => {
    let state = emptyTurnItems();
    state = applyOutput(state, {
      type: "usage_updated",
      data: {
        inputUncached: 1,
        inputCached: 2,
        cacheWrite: 0,
        output: 3,
        reasoning: 0,
        total: 6,
        contextUsed: 6,
        contextWindow: 200,
      },
    });
    state = applyOutput(state, {
      type: "limits_updated",
      data: [{ id: "five_hour", kind: "session", usedPercent: 40 }],
    });
    state = applyOutput(state, {
      type: "terminal",
      data: {
        outcome: "completed",
        threadId: "thread",
        turnId: "run1",
        disposition: "reusable",
        promptDropped: false,
      },
    });
    expect(state.usage?.total).toBe(6);
    expect(state.limits?.[0]?.usedPercent).toBe(40);
    expect(state.ended).toBe(true);
  });

  it("coalesces a live batch to each item's last state and the deltas after it", () => {
    const { upserts, deltas } = coalesceOutputs([
      upsert(text("a", 0, "He", true)),
      delta("a", "l"),
      upsert(text("a", 0, "Hel", true)),
      delta("a", "l"),
      delta("a", "o"),
      upsert(command("b", 1, "running")),
      delta("b", "x", "output"),
    ]);
    expect(
      upserts.map((item) => [item.id, item.type === "assistant_message" && item.text]),
    ).toEqual([
      ["a", "Hel"],
      ["b", false],
    ]);
    expect(deltas).toEqual([
      { itemId: "a", field: "text", chunk: "lo" },
      { itemId: "b", field: "output", chunk: "x" },
    ]);
  });

  it("shrinks an item that would not fit the relay budget", () => {
    const huge = command("c", 2, "completed", "x".repeat(80_000));
    const fitted = fitItem(huge, 13_600);
    expect(fitted).not.toBeNull();
    expect(byteSize(fitted)).toBeLessThanOrEqual(13_600);
    expect(fitted?.id).toBe("c");
  });
});

describe("what a turn shows", () => {
  const items: Item[] = [
    { ...base("r", 0), type: "reasoning", text: "Thinking about it", streaming: false },
    text("a", 1, "Let me look."),
    command("b", 2, "completed", "4"),
    {
      ...base("f", 3),
      type: "file_change",
      path: "notes.txt",
      changes: [{ path: "notes.txt", kind: "update" }],
      additions: 2,
      deletions: 1,
    },
    {
      ...base("s", 4),
      type: "user_message",
      text: "Also count the folders",
      attachments: [],
      intent: "steer",
    },
    text("e", 5, "There are 4."),
    {
      ...base("t", 6),
      type: "todo_list",
      steps: [
        { id: "1", text: "Count", status: "completed", depth: 0 },
        { id: "2", text: "Report", status: "running", depth: 0 },
      ],
    },
    {
      ...base("q", 7, "waiting"),
      type: "approval_request",
      requestId: "request:1",
      kind: "command",
      prompt: "Bash: rm -rf build",
      options: [],
    },
    {
      ...base("h", 8, "running"),
      native: { strength: "strong", id: "toolu_h" },
      type: "subagent",
      subagentId: "h",
      prompt: "Look around",
    },
    { ...base("hc", 9), parentId: "h", type: "file_read", path: "a.md" },
    {
      ...base("ht", 10),
      native: { strength: "strong", id: "toolu_h" },
      type: "tool",
      name: "Agent",
      input: { description: "Look around" },
      pictures: [],
    },
  ];

  it("lays the turn out as what the agent wrote between its runs of steps", () => {
    const segments = turnSegments(items);
    expect(segments.map((segment) => segment.kind)).toEqual(["text", "steps", "said", "text"]);
    expect(segments[1]!.steps!.map((step) => step.name)).toEqual(["Bash", "apply_patch"]);
    expect(segments[1]!.steps![0]).toMatchObject({ id: "toolu_b", state: "completed" });
    expect(segments[2]!.text).toBe("Also count the folders");
    expect(reasoningOf(items)).toBe("Thinking about it");
    expect(itemsToProgress(items).map((step) => step.type)).toEqual([
      "note",
      "tool",
      "tool",
      "note",
    ]);
  });

  it("finds the tasks, the waiting cards, the helpers and the changed files", () => {
    expect(todosOf(items).todos.map((todo) => todo.status)).toEqual(["complete", "active"]);
    expect(waitingApprovals(items).map((card) => card.requestId)).toEqual(["request:1"]);
    const [helper] = helpersOf(items);
    expect(helper).toMatchObject({ id: "toolu_h", state: "working", title: "Look around" });
    expect(helper!.steps.map((step) => step.name)).toEqual(["Read"]);
    expect(changedFiles(items, () => null)).toEqual([{ path: "notes.txt", added: 2, removed: 1 }]);
  });
});

describe("an old stored turn", () => {
  it("reads into items: its thinking, notes, steps, answer and tasks", () => {
    const items = itemsFromV1({
      turnId: "run0",
      threadId: "thread",
      content: "Done, 4 files.",
      progress: [
        { type: "note", text: "Counting." },
        {
          type: "tool",
          id: "toolu_1",
          name: "Bash",
          state: "completed",
          args: { command: "ls" },
          result: { stdout: "4" },
        },
        { type: "tool", id: "toolu_2", name: "Read", state: "failed", error: "No such file" },
        { type: "tool", id: "toolu_3", name: "Grep", state: "running" },
      ],
      engine: {
        thinking: "Hmm",
        todos: [{ content: "Count", status: "complete" }],
      },
      done: true,
    });
    expect(items.map((item) => item.type)).toEqual([
      "reasoning",
      "assistant_message",
      "tool",
      "tool",
      "tool",
      "assistant_message",
      "todo_list",
    ]);
    expect(items.map((item) => item.status)).toEqual([
      "completed",
      "completed",
      "completed",
      "failed",
      "failed",
      "completed",
      "completed",
    ]);
    const progress = itemsToProgress(items);
    expect(progress[1]).toMatchObject({ type: "tool", id: "toolu_1", result: { stdout: "4" } });
    expect(progress[2]).toMatchObject({ type: "tool", state: "failed", error: "No such file" });
  });

  it("doesn't repeat an answer that its last note already said", () => {
    const items = itemsFromV1({
      turnId: "run0",
      threadId: "thread",
      content: "Here it is.",
      progress: [{ type: "note", text: "Here it is." }],
      done: true,
    });
    expect(items.filter((item) => item.type === "assistant_message")).toHaveLength(1);
  });
});
