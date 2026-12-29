import { useCallback, type RefObject, type SetStateAction } from "react";
import { create } from "zustand";
import { ComposerReferenceChip } from "@misty/ui";
import { withReplyQuote } from "@misty/work/conversation/reply_quote";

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
