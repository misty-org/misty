// Includes T3 Code ContextHandoffBudget.test.ts vectors (3230a8a3, MIT © 2026 T3 Tools Inc.).
import { expect, it } from "vitest";
import {
  handoffBudget,
  historyCost,
  selectHistory,
  type HistoricalMessage,
} from "./handoff_budget";
import { handoffHistory, handoffPreview } from "./handoff_history";
import type { OpenedMessage } from "./thread_types";

function message(itemId: string, role: "user" | "assistant", text: string): HistoricalMessage {
  return {
    itemId,
    role,
    text,
    threadId: "source",
    runId: itemId,
    providerThreadId: null,
    status: "completed",
    kind: role === "user" ? "user_message" : "assistant_message",
  };
}

it("omits oversized multilingual items intact while preserving initial constraints and recent work", () => {
  const first = message("a", "user", "Keep this requirement.");
  const last = message("d", "assistant", "Progress");
  const selection = selectHistory({
    messages: [
      first,
      message("b", "assistant", "界🧪".repeat(20000)),
      message("c", "assistant", "a".repeat(4000)),
      last,
    ],
    coverage: "One thread",
    budget: 3000,
  });
  expect(selection.messages).toEqual([first, last]);
  expect(selection.omittedItems).toBe(2);
  expect(historyCost(selection.messages, selection.context)).toBeLessThanOrEqual(3000);
});

it("counts UTF-8 and JSON escaping across 500 messages", () => {
  const messages = Array.from({ length: 500 }, (_, i) =>
    message("item:" + i, i % 2 ? "assistant" : "user", '\u0000\\"🧪界'.repeat(15)),
  );
  for (const budget of [1024, 4000, 16000]) {
    const selected = selectHistory({ messages, coverage: "Earlier chat", budget });
    expect(historyCost(selected.messages, selected.context)).toBeLessThanOrEqual(budget);
    expect(selected.omittedItems).toBeGreaterThan(0);
  }
});

it("reserves space for instructions, the complete next prompt and work in a new window", () => {
  const base = { tokenCap: 16000, userText: "prompt", agentInstructions: "profile" };
  expect(handoffBudget(base)).toBe(64000);
  const small = { ...base, modelContextWindow: 8000 };
  expect(handoffBudget(small)).toBeLessThan(4000);
  expect(handoffBudget({ ...small, agentInstructions: "🧪".repeat(2000) })).toBe(0);
  const source = {
    prompt: "界".repeat(2000),
    messages: [message("1", "user", "Hello")],
    hasOlder: false,
  };
  expect(() => handoffPreview(source, { contextWindow: 8000, instructions: "" }, "loaded")).toThrow(
    /No intact/,
  );
  expect(
    handoffPreview(source, { instructions: "" }, "loaded").prompt.endsWith(source.prompt),
  ).toBe(true);
});

const saved = (id: string, kind: string, more: object = {}, fields: object = {}): OpenedMessage =>
  ({
    row: { id, kind, thread_id: "t", sender_user_id: "me", ...fields },
    nonce: id,
    ...more,
  }) as unknown as OpenedMessage;

it("limits scope to the active branch, deduplicates messages and excludes tools, secrets and reasoning", () => {
  const first = saved("a", "person", { text: "/reset then do this" });
  const opened = [
    first,
    first,
    saved(
      "b",
      "agent",
      {
        turn: {
          message: { content: "Fallback" },
          items: [
            { type: "assistant_message", text: "Partial response", status: "interrupted" },
            { type: "reasoning", text: "SECRET" },
            { type: "command", command: "SECRET", output: "SECRET", exitCode: 3 },
            { type: "tool", output: "SECRET" },
            { type: "file_change", path: "SECRET", diff: "SECRET" },
            { type: "assistant_message", parentId: "child", text: "SECRET" },
            { type: "secret_card", label: "SECRET" },
          ],
        },
      },
      { reply_to: "a" },
    ),
    saved("c", "comment", { text: "SECRET" }),
    saved("d", "report", { text: "SECRET" }),
    saved("e", "person", { text: "SECRET" }),
    saved("f", "agent", { turn: { message: { content: "SECRET" }, items: [] } }, { reply_to: "e" }),
    saved("g", "move", {}, { to_turn_nonce: "b" }),
    saved("h", "person", { text: "Newest" }),
  ];
  const original = JSON.stringify(opened);
  const messages = handoffHistory(opened, "me", "t");
  expect(messages.map((item) => item.text)).toEqual([
    "/\u2060reset then do this",
    "Partial response",
    "Command exited with code 3.",
    "Changed files in the original workspace.",
    "Newest",
  ]);
  expect(messages[1].status).toBe("partial");
  const source = { messages, prompt: "Continue", hasOlder: true };
  const target = { instructions: "" };
  const conversation = handoffPreview(source, target, "conversation");
  expect(conversation.prompt).toContain("Partial response");
  expect(conversation.prompt).not.toContain("Command exited");
  expect(conversation.omitted).toBe(2);
  const recent = handoffPreview(source, target, "recent");
  expect(recent.count).toBe(1);
  expect(recent.prompt).toContain("Newest");
  expect(recent.prompt).not.toContain("Partial response");
  expect(JSON.stringify(opened)).toBe(original);
});
it.each([{ thread_id: "other" }, { sender_user_id: "other" }, { runner_user_id: "other" }])(
  "rejects unrelated history %o",
  (change) => {
    expect(() =>
      handoffHistory([saved("a", "person", { text: "private" }, change)], "me", "t"),
    ).toThrow(/outside/);
  },
);

it("includes only individually chosen items and refuses to silently omit a selection", () => {
  const source = {
    messages: [
      message("1", "user", "hidden"),
      message("2", "assistant", "chosen"),
      message("3", "user", "🧪".repeat(2000)),
    ],
    hasOlder: false,
    prompt: "Follow up",
  };
  const target = { instructions: "" };
  const preview = handoffPreview(source, target, { items: ["2"] });
  expect(preview.prompt).toContain("chosen");
  expect(preview.prompt).not.toContain("hidden");
  expect(preview.omitted).toBe(2);
  expect(() => handoffPreview(source, target, { items: ["2", "3"] }, 1024)).toThrow(
    /selection exceeds/,
  );
  expect(() => handoffPreview(source, target, { items: [] })).toThrow(/Select at least/);
});
