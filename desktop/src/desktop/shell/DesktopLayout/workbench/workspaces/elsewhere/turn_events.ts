import type { AiInvocationEvent, EngineOutput } from "@/features/agents/transcript";

/** Turns what another computer's agent reports into the events a run on this computer has. */
export function turnEvents() {
  /** How much of each message was passed on, so a whole message adds only what is new. */
  const said = new Map<string, number>();
  let text = "";
  let count = 0;
  const id = () => `elsewhere-${++count}`;

  const saying = (delta: string): AiInvocationEvent[] => {
    text += delta;
    return delta ? [{ id: id(), type: "response.delta", delta }] : [];
  };

  return {
    text: () => text,
    of(output: EngineOutput): AiInvocationEvent[] {
      const own: AiInvocationEvent = { id: id(), type: "engine.items", output };
      if (output.type === "item_delta" && output.data.field === "text") {
        const { itemId, chunk } = output.data;
        said.set(itemId, (said.get(itemId) ?? 0) + chunk.length);
        return [own, ...saying(chunk)];
      }
      if (output.type === "item_upserted" && output.data.type === "assistant_message") {
        const { id: itemId, text: whole } = output.data;
        const before = said.get(itemId) ?? 0;
        if (whole.length <= before) return [own];
        said.set(itemId, whole.length);
        return [own, ...saying(whole.slice(before))];
      }
      if (output.type !== "terminal") return [own];
      const end = output.data;
      if (end.outcome === "completed")
        return [own, { id: id(), type: "invocation.completed", state: "completed" }];
      if (end.outcome === "failed") {
        const error = end.failure.message;
        return [own, { id: id(), type: "invocation.failed", state: "failed", error }];
      }
      return [own, { id: id(), type: "invocation.canceled", state: "canceled" }];
    },
  };
}
