import { beforeEach, expect, it } from "vitest";
import type { Item } from "@misty/work/turns/turn_item_types";
import { turnSegments } from "@misty/work/turns/turn_items";
import { turnView } from "@misty/work/turns/turn_view";
import { applyTurnOutput, baseTurnItems, useTurnItemsStore } from "./turn_items_store";

const said = (id: string, text: string) =>
  ({ id, type: "assistant_message", text, status: "running", streaming: true }) as unknown as Item;
const report = (id: string, text: string) =>
  applyTurnOutput("run", { type: "item_upserted", data: said(id, text) });
const shown = () =>
  turnSegments(turnView(useTurnItemsStore.getState().byRun.run)?.items ?? []).map(
    (segment) => segment.text,
  );

beforeEach(() => useTurnItemsStore.setState({ byRun: {} }));

it("shows a reply once while the agent and the saved conversation both hold it", () => {
  baseTurnItems("run", [said("saved", "Fixed.")]);
  report("engine", "Fixed. It counts");
  expect(shown()).toEqual(["Fixed. It counts"]);
  baseTurnItems("run", [said("saved", "Fixed. It counts")]);
  report("engine", "Fixed. It counts");
  expect(shown()).toEqual(["Fixed. It counts"]);
});

it("keeps what was said before when the agent goes on in a new message", () => {
  baseTurnItems("run", [said("saved", "Looking now. Found")]);
  report("second", "Found it");
  expect(shown()).toEqual(["Looking now. Found it"]);
});

it("adds a reply the saved conversation does not hold yet", () => {
  baseTurnItems("run", [said("saved", "Looking now.")]);
  report("second", "Which one?");
  expect(shown()).toEqual(["Looking now.\n\nWhich one?"]);
});
