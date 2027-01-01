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

function safeTag(value: string): string {
  const cleaned = value.replace(/[^A-Za-z0-9_-]/g, "");
  return cleaned.slice(-10) || "turn";
}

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
    const clonedRunId = `fork_${convTag}_${index}_${safeTag(turn.run.id)}`;
    return {
      run: {
        ...turn.run,
        id: clonedRunId,
        session_id: targetConversationId,
        workspace_id: targetWorkspaceId,
      },
      events: turn.events.map((event) => {
        if (
          event.kind === itemEvent &&
          event.payload.item &&
          typeof event.payload.item === "object"
        ) {
          return {
            ...event,
            run_id: clonedRunId,
            payload: {
              ...event.payload,
              item: {
                ...(event.payload.item as Record<string, unknown>),
                turnId: clonedRunId,
                threadId: targetConversationId,
              },
            },
          };
        }
        return {
          ...event,
          run_id: clonedRunId,
        };
      }),
      nextSeq: turn.nextSeq,
      status: turn.status,
    };
  });
}

export function defaultForkTitle(sourceTitle: string): string {
  const trimmed = sourceTitle.trim();
  if (!trimmed || trimmed.toLowerCase() === "new thread") return "Fork";
  return trimmed.startsWith("Fork - ") ? trimmed : `Fork - ${trimmed}`;
}

export function defaultForkBranch(label: string): string {
  const words = label
    .toLowerCase()
    .replace(/^fork\s*-\s*/, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 32)
    .replace(/-+$/g, "");
  const suffix =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().slice(0, 4)
      : Math.random().toString(36).slice(2, 6);
  return `fork/${words || "branch"}-${suffix}`;
}
