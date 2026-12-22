import { describe, expect, it } from "vitest";
import { turnPhrase } from "@/features/agents/progress/turn_model";
import type { EngineOutput, Item } from "./turn_item_types";
import { applyOutput, emptyTurnItems, itemsToProgress, type TurnItems } from "./turn_items";
import { itemsOfEvents } from "./turn_items_store";
import { planWaiting, questionWaiting, turnView, turnWaiting } from "./turn_view";

const base = (id: string, ordinal: number, status: Item["status"] = "completed") => ({
  id,
  threadId: "thread",
  turnId: "run1",
  ordinal,
  status,
});

const fold = (outputs: EngineOutput[]): TurnItems => outputs.reduce(applyOutput, emptyTurnItems());

const upsert = (item: Item): EngineOutput => ({ type: "item_upserted", data: item });

const question: Item = {
  ...base("q", 2, "waiting"),
  type: "input_request",
  requestId: "r1",
  questions: [
    { id: "a", question: "Which?", options: [{ label: "One" }], multiple: false, freeText: true },
  ],
};

const plan = (review: Extract<Item, { type: "proposed_plan" }>["review"]): Item => ({
  ...base("p", 3, "completed"),
  type: "proposed_plan",
  planId: "codex/p",
  markdown: "# Ship\n1. Build",
  streaming: false,
  review,
});

describe("a turn read from its items", () => {
  it("knows nothing of a run that sent no items", () => {
    expect(turnView(undefined)).toBeUndefined();
    expect(turnView(emptyTurnItems())).toBeUndefined();
  });

  it("gathers thinking, the answer, the model and a question that waits", () => {
    const view = turnView(
      fold([
        { type: "session_updated", data: { model: "sonnet", effort: "high" } },
        upsert({ ...base("r", 0), type: "reasoning", text: "Hmm", streaming: false }),
        upsert({ ...base("a", 1), type: "assistant_message", text: "Here.", streaming: false }),
        upsert(question),
      ]),
    )!;
    expect(view.thinking).toBe("Hmm");
    expect(view.answering).toBe(true);
    expect(view.model).toBe("sonnet");
    expect(view.effort).toBe("high");
    expect(view.questions.filter(questionWaiting)).toHaveLength(1);
    expect(turnWaiting(view)).toBe(true);
    expect(turnPhrase({ progress: [], engine: view, writing: true }).phrase).toBe(
      "Waiting for you",
    );
  });

  it("says a retry while its error is the last thing, and forgets it once the turn ends", () => {
    const retry: Item = {
      ...base("e", 0),
      type: "error",
      failure: { class: "provider_error", message: "Overloaded" },
      retry: { attempt: 2, maxAttempts: 5 },
    };
    const live = turnView(fold([upsert(retry)]))!;
    expect(live.retry).toEqual({ attempt: 2, max: 5, message: "Overloaded" });
    expect(turnPhrase({ progress: [], engine: live, writing: false }).phrase).toBe(
      "Retrying, attempt 2 of 5 — Overloaded",
    );
    const noReason: Item = {
      ...base("e2", 0),
      type: "error",
      failure: { class: "provider_error", message: "  " },
      retry: { attempt: 2, maxAttempts: 5 },
    };
    const liveNoReason = turnView(fold([upsert(noReason)]))!;
    expect(turnPhrase({ progress: [], engine: liveNoReason, writing: false }).phrase).toBe(
      "Retrying, attempt 2 of 5",
    );
    const ended = turnView({ ...fold([upsert(retry)]), ended: true })!;
    expect(ended.retry).toBeUndefined();
  });

  it("keeps a plan waiting after its turn ended, as Codex's does, until it is answered", () => {
    const waiting = turnView({
      ...fold([upsert(plan({ state: "waiting", requestId: "r" }))]),
      ended: true,
    })!;
    expect(planWaiting(waiting.plan)).toBe(true);
    expect(turnWaiting(waiting)).toBe(true);
    expect(turnPhrase({ progress: [], engine: waiting, writing: false }).phrase).toBe(
      "Waiting for you to review the plan",
    );
    const approved = turnView(fold([upsert(plan({ state: "approved" }))]))!;
    expect(planWaiting(approved.plan)).toBe(false);
  });

  it("marks compacting and background work only while the turn runs", () => {
    const outputs: EngineOutput[] = [
      upsert({ ...base("c", 0, "running"), type: "compaction" }),
      { type: "background_work", data: { pending: 2 } },
    ];
    const live = turnView(fold(outputs))!;
    expect(live.compacting).toBe(true);
    expect(live.background).toBe(2);
    const done = turnView({ ...fold(outputs), ended: true })!;
    expect(done.compacting).toBe(false);
    expect(done.background).toBe(0);
  });

  it("offers Force stop only while an unanswered interrupt stays open", () => {
    const interrupt: Item = {
      ...base("i", 0, "running"),
      type: "interrupt_request",
      byUser: "ana",
      unresponsiveAtMs: 10_000,
    };
    expect(turnView(fold([upsert(interrupt)]))!.unresponsive?.id).toBe("i");
    expect(
      turnView(fold([upsert({ ...interrupt, status: "completed" })]))!.unresponsive,
    ).toBeUndefined();
  });

  it("is rebuilt from a run's stored events, ending with the run", () => {
    const state = itemsOfEvents([
      { id: "1", type: "engine.items", output: upsert(question) },
      { id: "2", type: "invocation.canceled", state: "canceled" },
    ]);
    expect(state?.ended).toBe(true);
    expect(turnView(state)!.questions).toHaveLength(1);
    expect(itemsOfEvents([{ id: "1", type: "response.delta", delta: "hi" }])).toBeUndefined();
  });

  it("names the step that runs now from its items", () => {
    const view = turnView(
      fold([
        upsert({
          ...base("cmd", 0, "running"),
          native: { strength: "strong", id: "toolu_1" },
          title: "Run the tests",
          type: "command",
          command: "npm test",
          outputTruncated: false,
          failedOutput: false,
        }),
      ]),
    )!;
    const status = turnPhrase({
      progress: itemsToProgress(view.items),
      engine: view,
      writing: false,
    });
    expect(status.talking).toBe(false);
    expect(status.phrase).toMatch(/Run the tests|npm test/);
  });
});
