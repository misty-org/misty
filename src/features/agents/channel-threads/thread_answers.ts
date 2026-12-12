import { sendRealtimeMessage } from "@/api/realtime/realtime_extras";
import { answerHere } from "@/features/agents/turns/turn_answers";
import { itemList, waitingApprovals } from "@/features/agents/turns/turn_items";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import type { TurnItems } from "@/features/agents/turns/turn_items";
import type { ApprovalDecision } from "@/features/agents/turns/turn_item_types";
import type { ThreadEntry } from "./thread_store";
import type { ThreadPlace } from "./thread_types";
import { runningRunId } from "./thread_runner";

const decisions = new Set([
  "allow_once",
  "allow_thread",
  "allow_always",
  "deny",
  "deny_with_note",
  "cancel",
]);

export function turnSenderOf(entry: ThreadEntry | undefined, runId: string): string | undefined {
  if (!entry || !runId) return undefined;
  const live = Object.values(entry.live).find((turn) => turn.invocationId === runId);
  const replyTo =
    live?.replyTo ??
    entry.messages.find((message) => message.turn?.invocationId === runId)?.row.reply_to ??
    undefined;
  if (!replyTo) return live?.userId;
  return entry.messages.find((message) => message.row.id === replyTo)?.row.sender_user_id;
}

export function mayAnswerTurn(
  entry: ThreadEntry | undefined,
  runId: string,
  me: string,
  canApprove: boolean,
  leaseUserId?: string | null,
): boolean {
  if (!me || !runId) return false;
  if (canApprove || turnSenderOf(entry, runId) === me) return true;
  if (entry && runningRunId(entry.place.threadId) === runId) return true;
  return Boolean(leaseUserId) && leaseUserId === me;
}

export const answerWaitMs = 10_000;

const refusedLines: Record<string, string> = {
  forbidden: "You can't answer this agent's asks in this channel.",
  invalid: "Misty couldn't send that answer.",
  not_running: "That turn isn't running any more.",
};

const refusals = new Map<string, (code: string) => void>();

function answered(state: TurnItems | undefined, requestId: string): boolean {
  const items = itemList(state);
  const asked = items.some(
    (item) => item.type === "approval_request" && item.requestId === requestId,
  );
  return asked && !waitingApprovals(items).some((item) => item.requestId === requestId);
}

export function receiveRefusal(threadId: string, requestId: string, code: string) {
  if (threadId && requestId) refusals.get(`${threadId} ${requestId}`)?.(code);
}

export async function answerThreadApproval(
  place: ThreadPlace,
  runId: string,
  requestId: string,
  decision: ApprovalDecision,
): Promise<void> {
  if (runningRunId(place.threadId) === runId) return answerHere(runId, requestId, decision);
  const key = `${place.threadId} ${requestId}`;
  return new Promise<void>((resolve, reject) => {
    let settled = false;
    let unwatch = () => {};
    const done = (error?: string) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      if (refusals.get(key) === refuse) refusals.delete(key);
      unwatch();
      if (error) reject(new Error(error));
      else resolve();
    };
    const refuse = (code: string) => done(refusedLines[code] ?? refusedLines.invalid);
    const timer = setTimeout(
      () => done("Your answer didn't reach the agent. Try again."),
      answerWaitMs,
    );
    refusals.set(key, refuse);
    unwatch = useTurnItemsStore.subscribe((state) => {
      if (answered(state.byRun[runId], requestId)) done();
    });
    const sent = sendRealtimeMessage({
      type: "agent_answer",
      thread_id: place.threadId,
      request_id: requestId,
      decision,
    });
    if (!sent) done("You're offline, so your answer wasn't sent.");
  });
}

export function readDecision(value: unknown): ApprovalDecision | null {
  if (!value || typeof value !== "object") return null;
  const { decision, note } = value as { decision?: unknown; note?: unknown };
  if (typeof decision !== "string" || !decisions.has(decision)) return null;
  if (decision === "deny_with_note")
    return typeof note === "string" && note.trim()
      ? { decision, note: note.slice(0, 8_000) }
      : { decision: "deny" };
  return { decision } as ApprovalDecision;
}

export function receiveAnswer(threadId: string, requestId: string, raw: unknown, byUserId = "") {
  const runId = runningRunId(threadId);
  const decision = readDecision(raw);
  if (!runId || !requestId || !decision) return;
  void answerHere(runId, requestId, decision, byUserId || undefined).catch(() => undefined);
}
