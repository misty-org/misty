import { describe, expect, it } from "vitest";
import {
  compactTurn,
  interruptedTurn,
  readSavedTurn,
  withSavedTurns,
  type ConversationTurn,
} from "./saved_turns";
import { turnsConversation } from "./turns_conversation";

const at = (minute: number) => new Date(Date.UTC(2026, 11, 22, 9, minute)).toISOString();

function turn(id: string, minute: number, kinds: [string, Record<string, unknown>][] = []) {
  const value: ConversationTurn = {
    run: { id, owner_user_id: "me", session_id: "c1", prompt: `ask ${id}`, created_at: at(minute) },
    events: kinds.map(([kind, payload], index) => ({
      run_id: id,
      seq: index + 1,
      kind,
      timestamp: at(minute),
      payload,
    })),
    nextSeq: kinds.length + 1,
    status: "running",
  };
  return value;
}

const shown = (turns: ConversationTurn[]) =>
  turnsConversation({
    conversationId: "c1",
    title: "Tests",
    viewer: { id: "me", name: "You" },
    agent: { id: "a", name: "Claude", engine: "claude" },
    turns,
  });

const long = turn("r1", 1, [
  ["accepted", {}],
  ["running", { provider: "claude" }],
  ["reasoning_delta", { text: "Let me " }],
  ["reasoning_delta", { delta: "look." }],
  ["tool_call", { item_id: "t1", tool: "Bash", arguments: { command: "ls" } }],
  ["text_delta", { delta: "Two " }],
  ["text_delta", { delta: "files" }],
  ["tool_call", { item_id: "t1", tool: "Bash", arguments: { command: "ls" }, result: "a\nb" }],
  ["text_delta", { delta: "." }],
  ["completed", { model: "opus" }],
]);
long.status = "completed";

describe("saved turns", () => {
  it("reads the same after it is made smaller, saved and read again", () => {
    const small = compactTurn(long);
    expect(small.events.map((event) => event.kind)).toEqual([
      "accepted",
      "running",
      "reasoning_delta",
      "tool_call",
      "text_delta",
      "completed",
    ]);
    const read = readSavedTurn(JSON.parse(JSON.stringify(small)))!;
    const reply = shown([read]).conversation!.messages.at(-1)!;
    expect(reply.content).toBe("Two files.");
    expect(reply.reasoning).toBe("Let me look.");
    expect(reply.state).toBe("completed");
    expect(shown([read]).perTurn[0]!.result.turnItems.filter((i) => i.type === "tool")).toEqual([
      expect.objectContaining({ id: "t1", output: "a\nb" }),
    ]);
  });

  it("refuses what is not a turn", () => {
    for (const value of [null, "text", {}, { run: { id: "r" }, events: [], status: "running" }])
      expect(readSavedTurn(value)).toBeNull();
    expect(readSavedTurn({ ...long, status: "paused" })).toBeNull();
    expect(readSavedTurn({ ...long, events: [null, ...long.events] })?.nextSeq).toBe(11);
  });

  it("puts older pages first and replaces a turn with its newer copy", () => {
    const known = [turn("r2", 2), turn("r3", 3)];
    const newer = { ...turn("r3", 3), status: "completed" as const };
    const turns = withSavedTurns(known, [newer, turn("r1", 1)]);
    expect(turns.map((item) => `${item.run.id} ${item.status}`)).toEqual([
      "r1 running",
      "r2 running",
      "r3 completed",
    ]);
  });

  it("ends a turn its computer never finished, and leaves a finished one alone", () => {
    const ended = interruptedTurn(turn("r1", 1, [["running", {}]]), at(5));
    expect(ended.status).toBe("canceled");
    expect(shown([ended]).conversation!.messages.at(-1)!.state).toBe("canceled");
    expect(interruptedTurn(long, at(5))).toBe(long);
  });
});
