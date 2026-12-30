import type { SharedTurn } from "@misty/work/spaces/shared_workspaces";
import { expect, it } from "vitest";
import { chatOrder, chatTitle, queueInOrder, turnOfShared, withFresh } from "./shared_turns";

const turn = (id: string, minute: number, change: Partial<SharedTurn> = {}): SharedTurn => ({
  id,
  chat_id: "chat",
  user_id: "ann",
  device_id: "mac",
  engine_id: "claude",
  text: `Do ${id}`,
  state: "done",
  reason: "",
  position: 0,
  commit: "",
  change: minute,
  created_at: `2026-12-26T10:${String(minute).padStart(2, "0")}:00Z`,
  ...change,
});

it("puts a new version over the old one and leaves out what is further back", () => {
  const known = { turns: [turn("b", 5)], change: 5, hasOlder: true };
  const next = withFresh(known, [turn("b", 5, { change: 9, state: "failed" }), turn("a", 1, { change: 8 })]);
  expect(next.turns.map(({ id, state }) => [id, state])).toEqual([["b", "failed"]]);
  expect(next.change).toBe(9);
});

it("shows turns in the order they ran, without the ones that wait or never ran", () => {
  const all = [
    turn("late", 1, { started_at: "2026-12-26T11:00:00Z" }),
    turn("early", 2, { started_at: "2026-12-26T10:30:00Z" }),
    turn("waits", 3, { state: "queued" }),
    turn("taken out", 4, { state: "canceled" }),
  ];
  expect(chatOrder(all).map(({ id }) => id)).toEqual(["early", "late"]);
});

it("keeps the running turn in front of a new order", () => {
  const queue = [turn("run", 1, { state: "running" }), turn("a", 2, { state: "queued" }), turn("b", 3, { state: "queued" })];
  expect(queueInOrder(queue, ["b", "a"]).map(({ id }) => id)).toEqual(["run", "b", "a"]);
});

it("ends a turn the way the server says it ended", () => {
  const failed = turnOfShared(turn("x", 1, { state: "skipped", reason: "offline" }), "Ann");
  expect(failed.status).toBe("failed");
  expect(failed.events.at(-1)).toMatchObject({ kind: "failed", payload: { error: "Skipped. Ann's computer was offline." } });
  expect(turnOfShared(turn("y", 1, { state: "running" }), "Ann").status).toBe("running");
  expect(turnOfShared(turn("z", 1), "Ann").status).toBe("completed");
});

it("never takes someone's message for a turn that nobody typed", () => {
  const saved = { run: { id: "run", owner_user_id: "ann", session_id: "chat", prompt: "Hi", by_itself: true }, events: [], nextSeq: 1, status: "completed" };
  expect(turnOfShared(turn("x", 1, { turn: saved as unknown as SharedTurn["turn"] }), "Ann").run.by_itself).toBeUndefined();
});

it("names a chat after its first line", () => {
  expect(chatTitle("Fix the header\nand the footer")).toBe("Fix the header");
  expect(chatTitle(`${"word ".repeat(30)}`).length).toBeLessThanOrEqual(60);
});

it("does not misattribute locally answered questions when a teammate answer was not delivered", () => {
  const makeSaved = (answers: Record<string, string> | null) => ({
    run: { id: "run", owner_user_id: "ann", session_id: "chat", prompt: "Hi" },
    events: [
      {
        run_id: "run",
        seq: 1,
        kind: "item",
        timestamp: "2026-12-26T10:01:00Z",
        payload: {
          item: {
            id: "item_1",
            type: "input_request",
            requestId: "req_1",
            questions: [{ id: "q1", question: "Which port?" }],
            answers,
            status: answers ? "completed" : "waiting",
          },
        },
      },
    ],
    nextSeq: 2,
    status: "running",
  });

  const undelivered = turnOfShared(
    turn("race", 1, {
      state: "running",
      turn: makeSaved({ q1: "8080" }) as unknown as SharedTurn["turn"],
      question_answers: [
        {
          request_id: "req_1",
          answered_by_user_id: "ben",
          answered_by_name: "Ben",
          answer: { q1: "3000" },
          created_at: "2026-12-26T10:01:01Z",
        },
      ],
    }),
    "Ann",
  );
  expect(undelivered.events[0]?.payload.item).toMatchObject({
    answers: { q1: "8080" },
  });
  expect((undelivered.events[0]?.payload.item as Record<string, unknown>).answeredByUserId).toBeUndefined();

  const delivered = turnOfShared(
    turn("delivered", 2, {
      state: "running",
      turn: makeSaved({ q1: "3000" }) as unknown as SharedTurn["turn"],
      question_answers: [
        {
          request_id: "req_1",
          answered_by_user_id: "ben",
          answered_by_name: "Ben",
          answer: { q1: "3000" },
          delivered_at: "2026-12-26T10:01:02Z",
          created_at: "2026-12-26T10:01:01Z",
        },
      ],
    }),
    "Ann",
  );
  expect(delivered.events[0]?.payload.item).toMatchObject({
    answers: { q1: "3000" },
    answeredByUserId: "ben",
    answeredByName: "Ben",
  });

  const unanswered = turnOfShared(
    turn("open", 3, {
      state: "running",
      turn: makeSaved(null) as unknown as SharedTurn["turn"],
      question_answers: [
        {
          request_id: "req_1",
          answered_by_user_id: "ben",
          answered_by_name: "Ben",
          answer: { q1: "3000" },
          created_at: "2026-12-26T10:01:01Z",
        },
      ],
    }),
    "Ann",
  );
  expect(unanswered.events[0]?.payload.item).toMatchObject({
    answers: { q1: "3000" },
    status: "completed",
    answeredByUserId: "ben",
    answeredByName: "Ben",
  });
});
