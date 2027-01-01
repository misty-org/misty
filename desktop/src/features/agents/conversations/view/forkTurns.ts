import type { StructuredRunEvent } from "@misty/agent-kit/bots/structuredTranscript";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import {
  turnIsOver,
  turnStartedAt,
  type ConversationTurn,
} from "@misty/agent-kit/conversation/savedTurns";
import { itemEvent } from "@misty/agent-kit/turns/recordedItems";

export interface ForkSlice {
  atRunId: string | null;
  sourceTurns: ConversationTurn[];
}

/**
 * Selects the completed conversation turns up to and including the reply being forked.
 */
export function sliceTurnsUpToMessage(
  runs: readonly ConversationTurn[],
  message: GlobalAiMessage | null,
): ForkSlice {
  if (!runs.length) return { atRunId: message?.invocationId ?? null, sourceTurns: [] };
  let cutoff = -1;
  if (message?.invocationId) {
    cutoff = runs.findIndex((turn) => turn.run.id === message.invocationId);
  }
  if (cutoff < 0 && message?.createdAt) {
    const targetMs = Date.parse(message.createdAt);
    if (Number.isFinite(targetMs)) {
      for (let i = runs.length - 1; i >= 0; i -= 1) {
        if (turnStartedAt(runs[i]!) <= targetMs) {
          cutoff = i;
          break;
        }
      }
    }
  }
  const chosen = (cutoff >= 0 ? runs.slice(0, cutoff + 1) : [...runs]).filter((turn) =>
    turnIsOver(turn.status),
  );
  const lastRunId = chosen.at(-1)?.run.id ?? message?.invocationId ?? null;
  return { atRunId: lastRunId, sourceTurns: chosen };
}

export function safeTag(value: string): string {
  const cleaned = value.replace(/[^A-Za-z0-9_-]/g, "");
  return cleaned.slice(-10) || "turn";
}

/** Moves a turn's events to its copy in another conversation. */
export const eventsForCopy = (
  events: readonly StructuredRunEvent[],
  runId: string,
  conversationId: string,
): StructuredRunEvent[] =>
  events.map((event) =>
    event.kind === itemEvent && event.payload.item && typeof event.payload.item === "object"
      ? {
          ...event,
          run_id: runId,
          payload: {
            ...event.payload,
            item: { ...event.payload.item, turnId: runId, threadId: conversationId },
          },
        }
      : { ...event, run_id: runId },
  );

/**
 * Produces independent cloned turns for the forked conversation so its turn IDs, item store
 * keys, and saved turn rows never collide with the original conversation.
 */
export function cloneTurnsForFork(
  sourceTurns: readonly ConversationTurn[],
  targetConversationId: string,
  targetWorkspaceId: string,
): ConversationTurn[] {
  const convTag = safeTag(targetConversationId);
  return sourceTurns.map((turn, index) => {
    const id = `fork_${convTag}_${index}_${safeTag(turn.run.id)}`;
    return {
      ...turn,
      run: {
        ...turn.run,
        id,
        session_id: targetConversationId,
        workspace_id: targetWorkspaceId,
      },
      events: eventsForCopy(turn.events, id, targetConversationId),
    };
  });
}

export function defaultForkTitle(sourceTitle: string): string {
  const trimmed = sourceTitle.trim();
  if (!trimmed || trimmed.toLowerCase() === "new thread") return "Fork";
  return trimmed.startsWith("Fork - ") ? trimmed : `Fork - ${trimmed}`;
}

/** A branch named after a chat, with an end of its own so it is new. */
export function branchForCopy(prefix: string, label: string, otherwise: string): string {
  const words = label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 32)
    .replace(/-+$/g, "");
  return `${prefix}/${words || otherwise}-${crypto.randomUUID().slice(0, 4)}`;
}

export const defaultForkBranch = (label: string) =>
  branchForCopy("fork", label.replace(/^fork\s*-\s*/i, ""), "branch");
