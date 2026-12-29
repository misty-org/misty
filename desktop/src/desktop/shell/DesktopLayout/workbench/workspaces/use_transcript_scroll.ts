import { useCallback, useEffect, useLayoutEffect, useRef } from "react";
import { notify } from "@misty/ui";
import { errorText } from "@/shared/lib/format";
import { useFollowEnd } from "./use_follow_end";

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
  conversation?: { messages: { id: string }[] };
  working: boolean;
  hasOlder: boolean;
  loadOlder(): Promise<void>;
}) {
  const { element: transcript, transcriptRef, toEnd, shift, following } = useFollowEnd();
  const messageCount = conversation?.messages.length;
  const firstMessage = conversation?.messages[0]?.id;
  const placed = useRef({
    first: firstMessage,
    conversation: conversationId,
    height: 0,
    transcript,
    working,
  });
  useLayoutEffect(() => {
    if (!shown || !transcript) return;
    const before = placed.current;
    const added =
      before.first !== undefined &&
      before.first !== firstMessage &&
      before.conversation === conversationId;
    const switched = before.conversation !== conversationId || before.transcript !== transcript;
    // Earlier messages go in above what is being read. Switching threads jumps to the newest
    // message; otherwise stay where the reader scrolled unless they are following the bottom.
    if (added) shift(transcript.scrollHeight - before.height);
    else if (switched || following()) toEnd();
    placed.current = {
      first: firstMessage,
      conversation: conversationId,
      height: transcript.scrollHeight,
      transcript,
      working,
    };
  }, [
    conversationId,
    firstMessage,
    following,
    messageCount,
    shift,
    shown,
    toEnd,
    transcript,
    working,
  ]);

  const loading = useRef(false);
  const showEarlier = useCallback(() => {
    if (!hasOlder || loading.current || !transcript || transcript.scrollTop > nearTop) return;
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
