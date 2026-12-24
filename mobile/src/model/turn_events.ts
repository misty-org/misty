import { turnIsOver, type ConversationTurn, type TurnStatus } from "@misty/work/conversation/saved_turns";
import type { Item, ItemBody } from "@misty/work/turns/turn_item_types";

// Local turn event builders matching the server's saved_turns format.

/** The server and computers know things by it, so no two of them, on any phone, may be the same. */
export const newId = () => globalThis.crypto.randomUUID!();

type Event = [kind: string, payload: Record<string, unknown>];

export function newTurn(conversationId: string, prompt: string, at = Date.now(), files?: ConversationTurn["run"]["files"]): ConversationTurn {
  const created_at = new Date(at).toISOString();
  return {
    run: { id: newId(), session_id: conversationId, owner_user_id: "me", prompt, files, created_at },
    events: [],
    nextSeq: 1,
    status: "running",
  };
}

export function withEvents(turn: ConversationTurn, events: readonly Event[], status: TurnStatus = turn.status): ConversationTurn {
  const timestamp = new Date().toISOString();
  return {
    ...turn,
    status,
    nextSeq: turn.nextSeq + events.length,
    events: [
      ...turn.events,
      ...events.map(([kind, payload], index) => ({ run_id: turn.run.id, seq: turn.nextSeq + index, kind, timestamp, payload })),
    ],
  };
}

/** A whole step, question, plan or list, as `Item`s are recorded. */
export function itemEvent(body: ItemBody & Partial<Item>, id = newId()): Event {
  return ["item", { item: { id, threadId: "", turnId: "", ordinal: 0, status: "completed", ...body } }];
}

/** Changes an item that was recorded before. */
export function withItem(turn: ConversationTurn, matches: (item: Item) => boolean, change: (item: Item) => Item, status?: TurnStatus) {
  const item = turn.events
    .filter((event) => event.kind === "item")
    .map((event) => event.payload.item as Item)
    .findLast(matches);
  return item ? withEvents(turn, [["item", { item: change(item) }]], status) : turn;
}

export const liveTurn = (turns: readonly ConversationTurn[]) => turns.findLast((turn) => !turnIsOver(turn.status));
