import {
  changeConversationState,
  publicQuestionSet,
} from "@/features/agents/tools/run-state/conversation_state";
import { endOpenQuestionSets } from "@/features/agents/tools/run-state/questions";
import { useCollaborationStore } from "./store";
import type { ConversationMode, PermissionMode } from "./plan_types";

export async function admitLocalTurn(
  account: string,
  conversationId: string,
  turn: {
    mode?: ConversationMode;
    permissionMode?: PermissionMode;
  },
): Promise<void> {
  if (conversationId.startsWith("local-")) return;
  const ended = await changeConversationState(account, conversationId, (state) => {
    const { state: closed, ended } = endOpenQuestionSets(state, "superseded");
    return {
      next: {
        ...closed,
        mode: turn.mode ?? closed.mode,
        permissionMode: turn.permissionMode ?? closed.permissionMode,
      },
      result: ended,
    };
  });
  showEnded(conversationId, ended);
}

function showEnded(conversationId: string, ended: Parameters<typeof publicQuestionSet>[0][]) {
  for (const set of ended)
    useCollaborationStore.getState().applyEvent(conversationId, {
      type: "question.answered",
      questionSet: publicQuestionSet(set),
    });
}
