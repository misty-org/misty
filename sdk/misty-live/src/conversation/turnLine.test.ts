import { describe, expect, it } from "vitest";
import type { Item } from "@misty/agent-kit/turns/turnItemTypes";
import { applyOutput, emptyTurnItems } from "@misty/agent-kit/turns/turnItems";
import { turnView } from "@misty/agent-kit/turns/turnView";
import { turnLine } from "./turnLine";

const base = (id: string, ordinal: number, status: Item["status"] = "completed") => ({
  id,
  threadId: "thread",
  turnId: "run1",
  ordinal,
  status,
});

const viewOf = (...items: Item[]) =>
  turnView(
    items.reduce(
      (all, data) => applyOutput(all, { type: "item_upserted", data }),
      emptyTurnItems(),
    ),
  );

const said = (id: string, ordinal: number, text: string): Item => ({
  ...base(id, ordinal),
  type: "assistant_message",
  text,
  streaming: false,
});

describe("a turn in one line", () => {
  it("shows the last thing said, without its formatting", () => {
    const view = viewOf(
      said("a", 0, "Looking now."),
      said("b", 1, "**Five** buttons fixed.\n\n- [x] Close"),
    );
    expect(turnLine(view, "completed", "")).toBe("Five buttons fixed.");
  });

  it("shows what is asked before anything else", () => {
    const view = viewOf(said("a", 0, "One question."), {
      ...base("q", 1, "waiting"),
      type: "input_request",
      requestId: "r1",
      questions: [
        {
          id: "a",
          question: "Which one?",
          options: [{ label: "One" }],
          multiple: false,
          freeText: true,
        },
      ],
    });
    expect(turnLine(view, "running", "")).toBe("Which one?");
  });

  it("has words for every end, even with nothing recorded", () => {
    expect(turnLine(undefined, "completed", "")).toBe("Finished");
    expect(turnLine(undefined, "canceled", "")).toBe("Stopped");
    expect(turnLine(undefined, "failed", "")).toBe("This task didn’t finish");
  });
});
