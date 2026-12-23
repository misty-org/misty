import type { AiInvocationEvent } from "../runs/invocation_types";
import type { EngineOutput } from "./turn_item_types";
import { applyOutput, emptyTurnItems, type TurnItems } from "./turn_items";

export function engineOutputOf(event: AiInvocationEvent): EngineOutput | undefined {
  if (event.type !== "engine.items") return undefined;
  return event.output;
}

export function itemsOfEvents(events: readonly AiInvocationEvent[]): TurnItems | undefined {
  let state: TurnItems | undefined;
  for (const event of events) {
    const output = engineOutputOf(event);
    if (output) state = applyOutput(state ?? emptyTurnItems(), output);
    else if (state && event.type.startsWith("invocation.") && event.type !== "invocation.started")
      state = { ...state, ended: true };
  }
  return state;
}
