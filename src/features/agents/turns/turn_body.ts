import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import type {
  LiveBody,
  LiveBodyV1,
  StoredTurnMessage,
  TurnBody,
  TurnBodyV1,
} from "@/features/agents/channel-threads/thread_types";
import type { Item } from "./turn_item_types";
import { itemsFromV1, itemsToProgress } from "./turn_items";

const isObject = (value: unknown): value is Record<string, unknown> =>
  Boolean(value) && typeof value === "object" && !Array.isArray(value);

export function turnBodyV1ToItems(body: TurnBodyV1, threadId: string): Item[] {
  return itemsFromV1({
    turnId: body.invocationId || "turn",
    threadId,
    content: body.message.content ?? "",
    reasoning: body.message.reasoning,
    progress: body.message.progress,
    engine: body.engine,
    done: body.done,
  });
}

export function readTurnBody(raw: unknown, threadId: string): TurnBody | null {
  if (!isObject(raw) || !isObject(raw.message)) return null;
  if (raw.v === 2) {
    const body = raw as unknown as TurnBody;
    const items = Array.isArray(body.items) ? body.items : [];
    return {
      ...body,
      items,
      message: {
        ...body.message,
        progress: body.message.progress?.length ? body.message.progress : itemsToProgress(items),
      },
    };
  }
  if (raw.v === 1) {
    const body = raw as unknown as TurnBodyV1;
    return { ...body, v: 2, items: turnBodyV1ToItems(body, threadId) };
  }
  return null;
}

export function readLiveBody(raw: unknown): LiveBody | null {
  if (!isObject(raw) || !Array.isArray(raw.events)) return null;
  if (raw.v === 2) {
    const body = raw as unknown as LiveBody;
    return {
      ...body,
      upserts: Array.isArray(body.upserts) ? body.upserts : [],
      deltas: Array.isArray(body.deltas) ? body.deltas : [],
    };
  }
  if (raw.v === 1) return { ...(raw as unknown as LiveBodyV1), v: 2, upserts: [], deltas: [] };
  return null;
}

const carriedByItems = (type: string) => type === "engine.items" || type.startsWith("tool.");

export function liveEvents(
  events: readonly AiInvocationEvent[],
  itemized: boolean,
): AiInvocationEvent[] {
  return events.filter(
    (event) => event.type !== "engine.items" && !(itemized && carriedByItems(event.type)),
  );
}

export function storedMessage(
  message: StoredTurnMessage,
  items: readonly Item[],
): StoredTurnMessage {
  return items.length ? { ...message, progress: [] } : message;
}
