// T3 Code ProjectionStore.ts backward timeline pages and ContextHandoffService.ts
// manual history (3230a8a3, MIT © 2026 T3 Tools Inc.). A page belongs to the
// review only. It never populates the chat, recall index or live turn cache.
import { currentDraftOwner, localDrafts } from "@/features/agents/conversations/ask/draft_records";
import { readTurnBody } from "@/features/agents/turns/turn_body";
import { handoffHistory } from "./handoff_history";
import { verifyHandoffSource, type HandoffDraft, type HandoffTarget } from "./portable_handoff";
import { threadAPI } from "./thread_api";
import { decodeBody } from "./thread_body";
import type { AgentThreadMessageRow, OpenedMessage, PersonBody } from "./thread_types";

const pageSize = 50;

function openMessage(row: AgentThreadMessageRow): OpenedMessage {
  const nonce = (row.kind === "agent" ? row.turn_nonce : row.client_nonce) || row.id;
  if (row.kind === "person") {
    const text = decodeBody<PersonBody>(row.body)?.text;
    return { row, nonce, text: typeof text === "string" ? text : undefined };
  }
  if (row.kind === "agent")
    return { row, nonce, turn: readTurnBody(row.body, row.thread_id) ?? undefined };
  return { row, nonce };
}

export async function readEarlierHandoff(review: HandoffDraft, signal: AbortSignal) {
  signal.throwIfAborted();
  const before = review.opened[0]?.row.seq;
  if (!review.hasOlder || !Number.isSafeInteger(before) || before <= 0)
    throw Error("No earlier messages are available for this thread.");
  const { place, accountId } = review.input;
  const check = () => {
    signal.throwIfAborted();
    review.verify();
  };
  await verifyHandoffSource(review);
  check();
  const { messages: rows } = await threadAPI.messages(
    place.spaceId,
    place.channelId,
    place.threadId,
    before,
    pageSize,
    undefined,
    signal,
  );
  check();
  const ids = new Set(review.opened.map((item) => item.row.id));
  const seq = new Set<number>();
  if (
    rows.length > pageSize ||
    rows.some((row) => {
      if (
        !row.id ||
        ids.has(row.id) ||
        seq.has(row.seq) ||
        !Number.isSafeInteger(row.seq) ||
        row.seq <= 0 ||
        row.seq >= before ||
        row.thread_id !== place.threadId ||
        row.sender_user_id !== accountId ||
        (row.runner_user_id && row.runner_user_id !== accountId)
      )
        return true;
      ids.add(row.id);
      seq.add(row.seq);
      return false;
    })
  )
    throw Error("The earlier messages do not match this private history. Reopen the source chat.");
  const opened = [...rows.toSorted((a, b) => a.seq - b.seq).map(openMessage), ...review.opened];
  return {
    ...review,
    opened,
    messages: handoffHistory(opened, accountId, place.threadId),
    hasOlder: rows.length === pageSize,
  };
}

// Store just the text the user reviewed, optionally with the visible final
// answer. No provider IDs, tool state, approval answers or resume credentials.
export async function saveHandoffDraft(
  review: HandoffDraft,
  target: HandoffTarget,
  prompt: string,
  answer: string,
  signal: AbortSignal,
) {
  const owner = currentDraftOwner();
  const check = () => {
    signal.throwIfAborted();
    review.verify();
    target.verifyOwner();
    if (owner.account !== review.input.accountId || owner.spaceId !== review.input.place.spaceId)
      throw Error("Return to the original account and Space before saving.");
  };
  check();
  await verifyHandoffSource(review);
  check();
  const text = answer
    ? prompt + "\n\n[Previous response from " + target.name + "]\n" + answer
    : prompt;
  await localDrafts.save(owner, text);
  check();
}
