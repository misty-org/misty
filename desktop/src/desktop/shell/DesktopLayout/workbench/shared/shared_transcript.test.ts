import { describe, expect, it } from "vitest";
import type { SharedTurn } from "@misty/work/spaces/shared_workspaces";
import { at, recordOfTurn, testTurn } from "./shared.test_fixtures";
import { sharedConversation, turnWaits } from "./shared_transcript";

const names: Record<string, string> = { ana: "Ana", ben: "Ben" };
const viewer = { id: "ana", nameOf: (id: string) => names[id] ?? "Someone" };
const chat = { id: "chat", title: "Fix it", created_by: "ana", created_at: at(0) };
const show = (...turns: SharedTurn[]) => sharedConversation(chat, turns, viewer);

const said = recordOfTurn("b", [
  ["running", {}],
  ["text_delta", { delta: "Looking at it" }],
]);

describe("a shared chat's transcript", () => {
  it("shows each message with its sender, in the order they ran", () => {
    const { conversation, views } = show(
      testTurn("a", { state: "done", started_at: at(5) }),
      testTurn("b", { state: "running", user_id: "ben", started_at: at(2), turn: said }),
    );
    expect(views.map((view) => [view.turn.id, view.live])).toEqual([
      ["b", true],
      ["a", false],
    ]);
    const asked = conversation!.messages.filter((message) => message.role === "user");
    expect(asked.map(({ content, author }) => [content, author?.name, author?.mine])).toEqual([
      ["Do b", "Ben", false],
      ["Do a", "Ana", true],
    ]);
    expect(conversation!.messages[1]).toMatchObject({
      role: "assistant",
      content: "Looking at it",
      state: "streaming",
    });
  });

  it("leaves out what waits, and what was taken out before it ran", () => {
    expect(show(testTurn("a"), testTurn("b", { state: "canceled" })).conversation).toBeUndefined();
  });

  it("ends a turn the way the server says it ended", () => {
    const { conversation } = show(
      testTurn("a", { state: "skipped", reason: "offline", user_id: "ben" }),
      testTurn("b", { state: "canceled", started_at: at(2), turn: said, canceled_by: "ben" }),
    );
    const answers = conversation!.messages.filter((message) => message.role === "assistant");
    expect(answers[0]!.state).toBe("failed");
    expect(answers[0]!.content).toContain("Ben's computer was offline.");
    expect(answers[1]).toMatchObject({ state: "canceled", stoppedBy: "Ben" });
  });

  it("never takes someone's message for a turn that nobody typed", () => {
    const record = recordOfTurn("a", [["completed", {}]]);
    const { conversation } = show(
      testTurn("a", {
        state: "done",
        user_id: "ben",
        started_at: at(2),
        turn: { ...record, run: { ...record.run, by_itself: true } },
      }),
    );
    const [asked] = conversation!.messages;
    expect(asked).toMatchObject({ content: "Do a", author: { name: "Ben" } });
    expect(asked!.source).toBeUndefined();
  });

  it("offers to send again only what this person sent", () => {
    const { conversation } = show(
      testTurn("a", { state: "failed", reason: "lost" }),
      testTurn("b", { state: "failed", reason: "lost", user_id: "ben" }),
    );
    const answers = conversation!.messages.filter((message) => message.role === "assistant");
    expect(answers.map((message) => message.retryable)).toEqual([undefined, false]);
  });

  it("builds a turn again only when it changed", () => {
    const turn = testTurn("a", { state: "done" });
    expect(show(turn).views[0]).toBe(show(turn).views[0]);
    expect(show({ ...turn }).views[0]).not.toBe(show(turn).views[0]);
  });
});

it("knows when an agent waits for an answer", () => {
  const asks: [string, Record<string, unknown>] = [
    "approval_request",
    { approval_id: "one", tool: "bash", summary: "Run the tests" },
  ];
  const run = (...events: [string, Record<string, unknown>][]) =>
    testTurn("a", { state: "running", turn: recordOfTurn("a", [["running", {}], ...events]) });
  expect(turnWaits(run(), viewer)).toBe(false);
  expect(turnWaits(run(asks), viewer)).toBe(true);
  expect(
    turnWaits(run(asks, ["approval_decision", { approval_id: "one", decision: "deny" }]), viewer),
  ).toBe(false);
  expect(turnWaits({ ...run(asks), state: "done" }, viewer)).toBe(false);
});
