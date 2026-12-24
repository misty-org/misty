import { useCallback, useEffect, useMemo, useRef } from "react";
import { conversationOf } from "@/model/chat_store";
import type { Chat } from "@/model/chat_types";
import { sendLive } from "@/model/live";

const AGAIN_MS = 1000;
const OVER_MS = 1800;

/** Tells the others in a chat while this person writes in it. Without a chat it tells nobody. */
export function useTypingSignal(chat: Chat | undefined) {
  const told = useRef(0);
  const over = useRef<ReturnType<typeof setTimeout>>(undefined);
  const spaceId = chat?.spaceId;
  const conversationId = useMemo(() => (chat ? conversationOf(chat) : ""), [chat]);
  const stop = useCallback(() => {
    clearTimeout(over.current);
    if (!told.current || !spaceId) return;
    told.current = 0;
    sendLive({ type: "typing", space_id: spaceId, conversation_id: conversationId, active: false });
  }, [conversationId, spaceId]);
  useEffect(() => stop, [stop]);
  return useCallback(
    (text: string) => {
      if (!spaceId) return;
      if (!text.trim()) return stop();
      const now = Date.now();
      if (now - told.current >= AGAIN_MS) {
        told.current = now;
        sendLive({ type: "typing", space_id: spaceId, conversation_id: conversationId, active: true });
      }
      clearTimeout(over.current);
      over.current = setTimeout(stop, OVER_MS);
    },
    [conversationId, spaceId, stop],
  );
}
