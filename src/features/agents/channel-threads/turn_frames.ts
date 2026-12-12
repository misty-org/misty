import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import { liveEvents } from "@/features/agents/turns/turn_body";
import { coalesceOutputs, fitDelta, fitItem } from "@/features/agents/turns/turn_items";
import type { EngineOutput, Item, ItemDelta } from "@/features/agents/turns/turn_item_types";
import { byteSize, shrinkToFit } from "./thread_body";
import type { LiveBody, TurnBody } from "./thread_types";

export const frameLimit = 16_384;
export const liveBudget = 14_000;
export const turnBudget = 3_500_000;
const answerChars = 200_000;

export type LivePart =
  | { kind: "event"; value: AiInvocationEvent }
  | { kind: "upsert"; value: Item }
  | { kind: "delta"; value: ItemDelta };

export type LiveFrame = Omit<LiveBody, "seq">;

export function liveParts(
  events: AiInvocationEvent[],
  outputs: EngineOutput[],
  itemized: boolean,
  room = liveBudget - 400,
): LivePart[] {
  const parts: LivePart[] = [];
  for (const event of liveEvents(events, itemized)) {
    const fitted = shrinkToFit(event, room);
    if (fitted) parts.push({ kind: "event", value: fitted });
  }
  const { upserts, deltas } = coalesceOutputs(outputs);
  for (const item of upserts) {
    const fitted = fitItem(item, room);
    if (fitted) parts.push({ kind: "upsert", value: fitted });
  }
  for (const delta of deltas) {
    if (delta.field === "text") continue;
    const fitted = fitDelta(delta, room);
    if (fitted) parts.push({ kind: "delta", value: fitted });
  }
  return parts;
}

export function packLiveFrames(
  parts: readonly LivePart[],
  empty: () => LiveFrame,
  budget = liveBudget - 400,
): LiveFrame[] {
  const blank = byteSize(empty());
  const frames: LiveFrame[] = [];
  let frame = empty();
  let size = blank;
  for (const part of parts) {
    const more = byteSize(part.value) + 1;
    if (size + more > budget && size > blank) {
      frames.push(frame);
      frame = empty();
      size = blank;
    }
    if (part.kind === "event") frame.events.push(part.value);
    else if (part.kind === "upsert") frame.upserts.push(part.value);
    else frame.deltas.push(part.value);
    size += more;
  }
  if (frame.events.length || frame.upserts.length || frame.deltas.length) frames.push(frame);
  return frames;
}

function answerOnly(body: TurnBody, chars: number): TurnBody {
  return {
    ...body,
    message: {
      ...body.message,
      progress: [],
      reasoning: undefined,
      content: body.message.content.slice(0, chars),
    },
    items: body.items
      .filter((item) => item.type === "assistant_message" && !item.parentId)
      .map((item) =>
        item.type === "assistant_message" ? { ...item, text: item.text.slice(0, chars) } : item,
      ),
  };
}

export function fitTurnBody(body: TurnBody, budget = turnBudget): TurnBody {
  const whole = shrinkToFit(body, budget);
  if (whole) return whole;
  const lighter = shrinkToFit(
    {
      ...body,
      engine: undefined,
      message: {
        ...body.message,
        progress: [],
        content: body.message.content.slice(0, answerChars),
      },
      items: body.items.filter((item) => item.type !== "command" && item.type !== "tool"),
    },
    budget,
  );
  if (lighter) return lighter;
  const answer = answerOnly(body, answerChars);
  if (byteSize(answer) <= budget) return answer;
  const chars = Math.max(0, Math.floor(budget / 8));
  const short = answerOnly(body, chars);
  return byteSize(short) <= budget
    ? short
    : { ...short, items: [], message: { ...short.message, content: "" } };
}
