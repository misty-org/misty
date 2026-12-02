import { useStableCallback } from "@/shared/hooks/use_stable_callback";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { resumePrompt, withLedgerRows, type LedgerRow } from "@/features/agents/checkpoints/ledger";
import { loadThreadTurns, rewindThread, useThreadTurns } from "./thread_rewind";

export function useConversationTurnActions(
  conversation: GlobalAiConversation | undefined,
  send: (prompt: string, resume: boolean) => void,
  reportError: (message: string) => void = () => undefined,
) {
  const rewindTo = async (fromMessageId: string): Promise<boolean> => {
    const conversationId = conversation?.id;
    const messages = conversation?.messages ?? [];
    const index = messages.findIndex((message) => message.id === fromMessageId);
    if (!conversationId || index < 0) return false;
    if (!useMistyStore.getState().working) {
      const turns =
        useThreadTurns.getState().byThread[conversationId] ??
        (await loadThreadTurns(conversationId));
      const removed = new Set(
        messages
          .slice(index)
          .flatMap((message) => (message.invocationId ? [message.invocationId] : [])),
      );
      const kept = messages
        .slice(0, index)
        .flatMap((message) => (message.invocationId ? [message.invocationId] : []));
      const later = turns?.turns.filter((turn) => removed.has(turn.runId)) ?? [];
      if (turns && later.length) {
        const to = turns.turns
          .filter((turn) => kept.includes(turn.runId))
          .reduce((most, turn) => Math.max(most, turn.n), 0);
        try {
          await rewindThread(conversationId, to);
        } catch (error) {
          reportError(error instanceof Error ? error.message : String(error));
          return false;
        }
      }
    }
    useMistyStore.getState().rewindConversation(conversationId, fromMessageId);
    return true;
  };
  const retryPrompt = useStableCallback((prompt: string) => send(prompt, false));
  const resumeLedger = useStableCallback(
    (messageId: string, rows: LedgerRow[], only?: string[]) => {
      const messages = conversation?.messages ?? [];
      const index = messages.findIndex((message) => message.id === messageId);
      const conversationId = conversation?.id;
      if (index < 0 || !conversationId) return;
      const answer = messages[index]!;
      const next = messages[index + 1];
      void (async () => {
        if (next && !(await rewindTo(next.id))) return;
        useMistyStore
          .getState()
          .setMessageLedger(conversationId, messageId, withLedgerRows(answer.content, rows));
        send(resumePrompt(rows, only), true);
      })();
    },
  );
  const changeLedger = useStableCallback((messageId: string, rows: LedgerRow[]) => {
    const answer = conversation?.messages.find((message) => message.id === messageId);
    if (answer && conversation?.id)
      useMistyStore
        .getState()
        .setMessageLedger(conversation.id, messageId, withLedgerRows(answer.content, rows));
  });
  return { retryPrompt, resumeLedger, changeLedger };
}
