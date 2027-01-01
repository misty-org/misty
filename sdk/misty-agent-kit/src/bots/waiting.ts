import type { ServerRequest } from "@misty/live/conversation/conversationsApi";
import { wireList, wireOf, wireText } from "@misty/core/wireFields";
import type { BotApprovalQuestion } from "./botJobTypes";
import { botQuestionOf } from "./botWire";

/** The account event that says something new waits for the owner, or no longer does. */
export const waitingTopic = "waiting";

export type WaitingKind = "question" | "sign_in" | "finished" | "failed";

/** One thing across all Bots and agents that the owner should look at. */
export interface WaitingItem {
  id: string;
  kind: WaitingKind;
  bot_id: string;
  run_id: string;
  conversation_id: string;
  session_id: string;
  title: string;
  detail: string;
  created_at: string;
  question: BotApprovalQuestion | null;
}

const kinds: readonly WaitingKind[] = ["question", "sign_in", "finished", "failed"];

function waitingOf(value: unknown): WaitingItem {
  const raw = wireOf(value);
  return {
    id: wireText(raw.id),
    kind: kinds.find((kind) => kind === raw.kind) ?? "question",
    bot_id: wireText(raw.bot_id),
    run_id: wireText(raw.run_id),
    conversation_id: wireText(raw.conversation_id),
    session_id: wireText(raw.session_id),
    title: wireText(raw.title),
    detail: wireText(raw.detail),
    created_at: wireText(raw.created_at),
    question: raw.question ? botQuestionOf(raw.question) : null,
  };
}

/** Everything that waits for the owner: what blocks work first, then the newest. */
export async function listWaiting(request: ServerRequest): Promise<WaitingItem[]> {
  const answer = wireOf(await request("/me/waiting"));
  const blocks = (item: WaitingItem) =>
    item.kind === "question" || item.kind === "sign_in" ? 0 : 1;
  return wireList<unknown>(answer.items)
    .map(waitingOf)
    .sort((a, b) => blocks(a) - blocks(b) || b.created_at.localeCompare(a.created_at));
}

/** Takes something finished or failed off the list. */
export const seenWaiting = (request: ServerRequest, id: string) =>
  request<void>(`/me/waiting/${encodeURIComponent(id)}/seen`, { method: "POST", body: "{}" });
