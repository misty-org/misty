import { turnIsOver, type ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";

// Local turn event builders matching the server's saved_turns format.

/** The server and computers know things by it, so no two of them, on any phone, may be the same. */
export const newId = () => globalThis.crypto.randomUUID!();

export function newTurn(conversationId: string, prompt: string, at = Date.now(), files?: ConversationTurn["run"]["files"]): ConversationTurn {
  const created_at = new Date(at).toISOString();
  return {
    run: { id: newId(), session_id: conversationId, owner_user_id: "me", prompt, files, created_at },
    events: [],
    nextSeq: 1,
    status: "running",
  };
}

export const liveTurn = (turns: readonly ConversationTurn[]) => turns.findLast((turn) => !turnIsOver(turn.status));
