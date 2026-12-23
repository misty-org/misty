import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useEffect, useRef } from "react";
import {
  markSpaceChatReadLocally,
  spaceChatReadSaved,
} from "@/features/spaces/chat/space_conversations_resource";
import { showChat, useWindowViewing } from "./window_viewing";

export function useChatReadReceipts(options: {
  spaceId: string;
  conversationId: string;
  enabled: boolean;
  messages: SpaceMessage[];
  markSpaceRead: (spaceId: string, seq: number) => Promise<void>;
}) {
  const { spaceId, conversationId, enabled, messages, markSpaceRead } = options;
  const lastReadReceiptRef = useRef("");
  const viewing = useWindowViewing();
  useEffect(
    () => (enabled ? showChat(spaceId, conversationId) : undefined),
    [enabled, spaceId, conversationId],
  );
  useEffect(() => {
    if (!enabled || !viewing) return;
    const last = [...messages].reverse().find((message) => !message.local_delivery_state);
    if (!last) return;
    const receiptKey = `${spaceId}:${conversationId || "everyone"}:${last.seq}`;
    if (lastReadReceiptRef.current === receiptKey) return;
    lastReadReceiptRef.current = receiptKey;
    markSpaceChatReadLocally(spaceId, conversationId);
    const request = conversationId
      ? spacesAPI.markConversationRead(spaceId, conversationId, last.seq)
      : markSpaceRead(spaceId, last.seq);
    void request.then(
      () => spaceChatReadSaved(spaceId, conversationId),
      () => {
        if (lastReadReceiptRef.current === receiptKey) lastReadReceiptRef.current = "";
      },
    );
  }, [enabled, viewing, conversationId, markSpaceRead, messages, spaceId]);
}
