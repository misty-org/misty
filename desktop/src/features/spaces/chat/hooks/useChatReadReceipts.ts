import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useEffect, useRef } from "react";
import {
  markSpaceChatReadLocally,
  spaceChatReadSaved,
} from "@/features/spaces/chat/spaceConversationsResource";
import { showChat, useWindowViewing } from "./windowViewing";

const unreadHold = new Set<string>();

/** Pauses automatic read receipts on a chat until the user navigates away. */
export function holdChatReadReceipt(spaceId: string, conversationId: string): void {
  unreadHold.add(`${spaceId}:${conversationId || "everyone"}`);
}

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
  const holdKey = `${spaceId}:${conversationId || "everyone"}`;
  useEffect(() => {
    const clear = () => {
      unreadHold.delete(holdKey);
    };
    const cleanupShow = enabled ? showChat(spaceId, conversationId) : undefined;
    return () => {
      clear();
      cleanupShow?.();
    };
  }, [enabled, spaceId, conversationId, holdKey]);
  useEffect(() => {
    if (!enabled || !viewing || unreadHold.has(holdKey)) return;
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
  }, [enabled, viewing, conversationId, holdKey, markSpaceRead, messages, spaceId]);
}
