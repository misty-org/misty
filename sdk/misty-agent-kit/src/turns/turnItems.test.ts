import { describe, expect, it } from "vitest";
import { countEditLines } from "../progress/editLineStats";
import { closedItems } from "./recordedItems";
import type { EngineOutput, Item, ItemDelta } from "./turnItemTypes";
import {
  applyOutput,
  changedFiles,
  emptyTurnItems,
  helpersOf,
  itemList,
  itemsToProgress,
  reasoningOf,
  stepCount,
  todosOf,
  turnSegments,
  waitingApprovals,
} from "./turnItems";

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
    expect(segments.map((segment) => segment.kind)).toEqual([
      "thought",
      "text",
      "steps",
      "said",
      "text",
    ]);
    expect(segments[2]!.steps!.map((step) => step.name)).toEqual(["Bash", "apply_patch"]);
    expect(segments[2]!.steps![0]).toMatchObject({ id: "toolu_b", state: "completed" });
    expect(segments[3]!.text).toBe("Also count the folders");
    expect(reasoningOf(items)).toBe("Thinking about it");
    expect(itemsToProgress(items).map((step) => step.type)).toEqual([
      "note",
      "tool",
      "tool",
      "note",
    ]);
  });

  it("keeps thoughts, notices and a helper's words where they happened", () => {
    const thought = (id: string, ordinal: number, said: string): Item => ({
      ...base(id, ordinal),
      type: "reasoning",
      text: said,
      streaming: false,
    });
    const told = turnSegments([
      command("a", 0, "completed"),
      thought("t1", 1, "First"),
      command("b", 2, "cancelled"),
      thought("t2", 3, "Then"),
      { ...base("n", 4), type: "notice", level: "warning", message: "Slow" },
      thought("t3", 5, "Last"),
    ]);
    expect(told.map((segment) => segment.kind)).toEqual(["steps", "card", "thought"]);
    expect(told[0]!.steps!.map((step) => step.stopped)).toEqual([undefined, "skipped"]);
    expect(told[0]!.thinking).toEqual({ text: "First\n\nThen", over: true });
    const [helper] = helpersOf([
      { ...base("h", 0), type: "subagent", subagentId: "h", prompt: "Look", result: "Done" },
      { ...text("s", 1, "I look first."), parentId: "h" },
      { ...text("d", 2, "Done"), parentId: "h" },
    ]);
    expect(helper!.steps).toMatchObject([{ name: "Said", detail: "I look first.", said: true }]);
    expect(stepCount(helper!)).toBe(0);
  });

  it("shows a helper that hasn't had its turn yet as waiting", () => {
    const [helper] = helpersOf([
      { ...base("h", 0, "pending"), type: "subagent", subagentId: "h", prompt: "Look" },
    ]);
    expect(helper).toMatchObject({ state: "waiting", told: false });
  });

  it("counts each file of an edit by its own lines", () => {
    const change = (path: string, diff: string) => ({ path, kind: "update" as const, diff });
    const edit: Item = {
      ...base("f", 0),
      type: "file_change",
      path: "a",
      changes: [
        change("a", "--- a/a\n+++ b/a\n@@ -1 +1,2 @@\n-x\n+y\n+z"),
        change("b", "@@ -1 +0,0 @@\n-x"),
      ],
      additions: 2,
      deletions: 2,
    };
    expect(changedFiles([edit], countEditLines)).toEqual([
      { path: "a", added: 2, removed: 1 },
      { path: "b", added: 0, removed: 1 },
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

  it("leaves a background command open only when its turn was completed", () => {
    const items = [command("b", 0, "running"), text("a", 1, "Hel", true)];
    const states = (completed: boolean) =>
      closedItems(items, completed).map(({ status }) => status);
    expect(states(true)).toEqual(["running", "interrupted"]);
    expect(states(false)).toEqual(["interrupted", "interrupted"]);
  });
});
