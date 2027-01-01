import { useCallback, useMemo, useRef, type RefObject, type SetStateAction } from "react";
import { create } from "zustand";
import { ComposerReferenceChip } from "@misty-ui/desktop";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { withReplyQuote } from "@misty/agent-kit/conversation/replyQuote";
import { engineRunId } from "@features/agents";
import type { MessageTurnActions } from "@features/agents/transcript";
import { openSideQuestion, type RemoteSideQuestionRequest } from "@features/agents/transcript";
import { choicesElsewhere } from "./elsewhere/choicesElsewhere";
import { buildCarriedHistoryBlock } from "./elsewhere/deviceHandoff";
import { runElsewhere, stopElsewhere } from "./elsewhere/runElsewhere";
import { deleteTurnAndLater, editAndResendTurn, inspectTurnTruncateImpact } from "./turnTruncate";

// What each message box answers, until it is sent. Kept in this window, as the drafts are.
const useChatReplies = create<Record<string, string>>(() => ({}));

const replyKey = (where: readonly string[]) => JSON.stringify(where);

/** Makes a chat's next message an answer to these words. */
export function replyInChat(where: readonly string[], quote: string) {
  const { [replyKey(where)]: _before, ...rest } = useChatReplies.getState();
  const words = quote.trim();
  useChatReplies.setState(words ? { ...rest, [replyKey(where)]: words } : rest, true);
}

/** Replying to a message and editing one, in the chat whose message box is `where`. */
export function useChatReply(
  where: readonly [scope: string, workspaceId: string, target: string],
  textareaRef: RefObject<HTMLTextAreaElement | null>,
  setDraft: (value: SetStateAction<string>) => void,
) {
  const [scope, workspaceId, target] = where;
  const quote = useChatReplies((all) => all[replyKey([scope, workspaceId, target])]);

  const onReply = useCallback(
    (words: string) => {
      replyInChat([scope, workspaceId, target], words);
      textareaRef.current?.focus();
    },
    [scope, target, textareaRef, workspaceId],
  );
  const onEdit = useCallback(
    (words: string) => {
      setDraft((before) => (before.trim() ? `${before}\n\n${words}` : words));
      requestAnimationFrame(() => textareaRef.current?.focus());
    },
    [setDraft, textareaRef],
  );
  /** The message as it is sent: after the words it answers, which it then no longer waits with. */
  const takeReply = (words: string) => {
    if (!quote) return words;
    replyInChat([scope, workspaceId, target], "");
    return withReplyQuote(quote, words);
  };
  const chip = quote ? (
    <ComposerReferenceChip
      kind="Reply"
      label={quote.replace(/\s+/g, " ")}
      onRemove={() => replyInChat([scope, workspaceId, target], "")}
    />
  ) : undefined;
  return { quote, onReply, onEdit, takeReply, chip };
}

/**
 * Wires real in-place edit+branch (CHAT-20), delete+truncate (CHAT-21), and side-question
 * launching (CHAT-23) for a conversation, ready to pass to `MessageTurnActionsProvider`.
 */
export function useTurnMessageActions(params: {
  account: string;
  conversationId: string;
  workspaceId: string;
  folder?: string;
  runs: readonly ConversationTurn[];
  sendPrompt(text: string): Promise<void>;
  disabled?: boolean;
  /** Disables local edit/delete turn truncation while keeping `/btw` side questions available. */
  truncateDisabled?: boolean;
}): MessageTurnActions | undefined {
  const {
    account,
    conversationId,
    workspaceId,
    folder,
    runs,
    sendPrompt,
    disabled,
    truncateDisabled,
  } = params;

  const runsRef = useRef(runs);
  runsRef.current = runs;
  const sendPromptRef = useRef(sendPrompt);
  sendPromptRef.current = sendPrompt;

  const inspectTurnImpact = useCallback(
    (message: GlobalAiMessage) =>
      inspectTurnTruncateImpact({
        account,
        conversationId,
        workspaceId,
        runs: runsRef.current,
        message,
      }),
    [account, conversationId, workspaceId],
  );

  const onEditTurn = useCallback(
    async (
      message: GlobalAiMessage,
      nextText: string,
      options: { revertFiles: boolean; revertArtifacts: boolean },
    ) => {
      await editAndResendTurn({
        account,
        conversationId,
        workspaceId,
        folder,
        runs: runsRef.current,
        message,
        nextText,
        revertFiles: options.revertFiles,
        revertArtifacts: options.revertArtifacts,
        sendPrompt: sendPromptRef.current,
      });
    },
    [account, conversationId, folder, workspaceId],
  );

  const onDeleteTurn = useCallback(
    async (
      message: GlobalAiMessage,
      options: { revertFiles: boolean; revertArtifacts: boolean },
    ) => {
      await deleteTurnAndLater({
        account,
        conversationId,
        workspaceId,
        folder,
        runs: runsRef.current,
        message,
        revertFiles: options.revertFiles,
        revertArtifacts: options.revertArtifacts,
      });
    },
    [account, conversationId, folder, workspaceId],
  );

  const onAskSideQuestion = useCallback(
    (message?: GlobalAiMessage) => {
      openSideQuestion(conversationId, undefined, message ?? null);
    },
    [conversationId],
  );

  return useMemo(() => {
    if (disabled) return undefined;
    if (truncateDisabled) {
      return { onAskSideQuestion };
    }
    return {
      inspectTurnImpact,
      onEditTurn,
      onDeleteTurn,
      onAskSideQuestion,
    };
  }, [disabled, inspectTurnImpact, onAskSideQuestion, onDeleteTurn, onEditTurn, truncateDisabled]);
}

/**
 * Runs a side question on another computer (device or SSH host) using a dedicated side session ID
 * so the main running turn on that computer is never disturbed and work never silently falls back.
 */
export async function runRemoteSideQuestion(
  request: RemoteSideQuestionRequest,
): Promise<{ text: string; error?: string }> {
  const runId = await engineRunId(`side-${request.sideConversationId}-${request.exchangeId}`);
  let streamed = "";
  const onAbort = () => {
    void stopElsewhere(runId).catch(() => undefined);
  };
  request.signal.addEventListener("abort", onAbort, { once: true });
  try {
    const carriedHistory = request.history.length
      ? buildCarriedHistoryBlock(request.history)
      : undefined;
    return await runElsewhere({
      folder: request.folder,
      session: request.sideConversationId,
      runId,
      engine: request.engine,
      prompt: request.prompt,
      carriedHistory,
      choices: async () => {
        const picked = await choicesElsewhere(
          request.folder.hostId,
          request.engine,
          request.account,
          request.sideConversationId,
        );
        return {
          ...picked,
          mode: request.engine === "gemini" ? picked.mode : "plan",
        };
      },
      onEvent: (event) => {
        if (event.type === "response.delta") {
          streamed += event.delta;
          request.onText(streamed);
        } else if (event.type === "assistant.message") {
          streamed = event.text;
          request.onText(streamed);
        }
      },
    });
  } finally {
    request.signal.removeEventListener("abort", onAbort);
  }
}
