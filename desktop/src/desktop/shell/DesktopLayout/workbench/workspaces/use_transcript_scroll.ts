import { useCallback, useEffect, useLayoutEffect, useRef } from "react";
import { notify } from "@misty/ui";
import { errorText } from "@/shared/lib/format";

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
  const transcriptRef = useRef<HTMLDivElement | null>(null);
  const messageCount = conversation?.messages.length;
  const firstMessage = conversation?.messages[0]?.id;
  const placed = useRef({ first: firstMessage, conversation: conversationId, height: 0 });
  useLayoutEffect(() => {
    const transcript = transcriptRef.current;
    if (!shown || !transcript) return;
    const before = placed.current;
    const added =
      before.first !== undefined &&
      before.first !== firstMessage &&
      before.conversation === conversationId;
    // Earlier messages go in above what is being read. Anything else shows the newest message.
    transcript.scrollTop = added
      ? transcript.scrollTop + transcript.scrollHeight - before.height
      : transcript.scrollHeight;
    placed.current = {
      first: firstMessage,
      conversation: conversationId,
      height: transcript.scrollHeight,
    };
  }, [conversationId, firstMessage, shown, messageCount, working]);

  const loading = useRef(false);
  const showEarlier = useCallback(() => {
    const transcript = transcriptRef.current;
    if (!hasOlder || loading.current || !transcript || transcript.scrollTop > nearTop) return;
    loading.current = true;
    placed.current.height = transcript.scrollHeight;
    void loadOlder()
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }))
      .finally(() => {
        loading.current = false;
      });
  }, [hasOlder, loadOlder]);
  useEffect(() => {
    const transcript = transcriptRef.current;
    // A short page doesn't scroll, so it asks for more by itself.
    if (
      transcript &&
      transcript.clientHeight > 0 &&
      transcript.scrollHeight <= transcript.clientHeight
    )
      showEarlier();
  }, [firstMessage, showEarlier]);

  return { transcriptRef, showEarlier };
}
