import { useCallback, useEffect, useLayoutEffect, useRef } from "react";
import { notify } from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import { useFollowEnd } from "./useFollowEnd";

const nearTop = 400;

/** Keeps a chat on its newest message, and fetches earlier ones as the reader nears the top. */
export function useTranscriptScroll({
  shown,
  conversationId,
  conversation,
  working,
  hasOlder,
  loadOlder,
}: {
  shown: boolean;
  conversationId: string;
  conversation?: { messages: { id: string; role?: string }[] };
  working: boolean;
  hasOlder: boolean;
  loadOlder(): Promise<void>;
}) {
  const { element: transcript, transcriptRef, toEnd, shift, following } = useFollowEnd();
  const messages = conversation?.messages;
  const messageCount = messages?.length;
  const firstMessage = messages?.[0]?.id;
  const lastEntry = messages?.length ? messages[messages.length - 1] : undefined;
  const lastMessage = lastEntry?.id;
  const lastRole = lastEntry?.role;
  const placed = useRef({
    first: firstMessage,
    last: lastMessage,
    conversation: conversationId,
    height: 0,
    transcript,
    working,
  });

  // Keep cached scrollHeight synchronized after windowed row height measurements and explicit jumps
  // so prepending older pages always computes the exact added delta.
  useEffect(() => {
    if (!transcript) return;
    const syncHeight = () => {
      if (
        placed.current.transcript === transcript &&
        placed.current.conversation === conversationId
      ) {
        placed.current.height = transcript.scrollHeight;
      }
    };
    transcript.addEventListener("misty:scroll-position", syncHeight, { passive: true });
    return () => {
      transcript.removeEventListener("misty:scroll-position", syncHeight);
    };
  }, [conversationId, transcript]);

  useLayoutEffect(() => {
    if (!shown || !transcript) return;
    const before = placed.current;
    const added =
      before.first !== undefined &&
      before.first !== firstMessage &&
      before.conversation === conversationId;
    const switched = before.conversation !== conversationId || before.transcript !== transcript;
    const sentNewMessage =
      before.last !== undefined &&
      before.last !== lastMessage &&
      before.conversation === conversationId &&
      !added &&
      (lastRole === undefined || lastRole === "user");
    // Earlier messages go in above what is being read. Switching threads or sending a new prompt
    // jumps to the newest message; otherwise stay where the reader scrolled unless following bottom.
    if (added) shift(transcript.scrollHeight - before.height);
    else if (switched || sentNewMessage || following()) toEnd();
    placed.current = {
      first: firstMessage,
      last: lastMessage,
      conversation: conversationId,
      height: transcript.scrollHeight,
      transcript,
      working,
    };
  }, [
    conversationId,
    firstMessage,
    following,
    lastMessage,
    lastRole,
    messageCount,
    shift,
    shown,
    toEnd,
    transcript,
    working,
  ]);

  const loading = useRef(false);
  const showEarlier = useCallback(() => {
    if (!hasOlder || loading.current || !transcript) return;
    const threshold = Math.max(nearTop, Math.round(transcript.clientHeight * 0.5));
    if (transcript.scrollTop > threshold) return;
    loading.current = true;
    placed.current.height = transcript.scrollHeight;
    void loadOlder()
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }))
      .finally(() => {
        loading.current = false;
      });
  }, [hasOlder, loadOlder, transcript]);
  useEffect(() => {
    // A short page doesn't scroll, so it asks for more by itself.
    if (
      transcript &&
      transcript.clientHeight > 0 &&
      transcript.scrollHeight <= transcript.clientHeight
    )
      showEarlier();
  }, [firstMessage, showEarlier, transcript]);

  return { transcriptRef, showEarlier };
}
