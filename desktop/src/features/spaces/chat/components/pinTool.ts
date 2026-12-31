import { useEffect } from "react";
import { Pin, PinOff } from "lucide-react";
import type { MessageTool } from "@misty-ui/desktop";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useCanPin, useIsPinned, usePinnedStore } from "./pinnedStore";

export function usePinTool(
  spaceId: string,
  message: SpaceMessage,
  canManageMessages: boolean,
): MessageTool | null {
  const conversationId = message.conversation_id ?? "";
  const canPin = useCanPin(spaceId, canManageMessages);
  const pinned = useIsPinned(spaceId, conversationId, message.id);
  useEffect(() => {
    if (canPin) usePinnedStore.getState().ensure(spaceId, conversationId);
  }, [canPin, spaceId, conversationId]);
  if (!canPin || message.local_delivery_state || message.thread_root_id) return null;
  return {
    id: "pin",
    icon: pinned ? PinOff : Pin,
    label: pinned ? "Unpin message" : "Pin message",
    onSelect: () =>
      void usePinnedStore.getState().setPinned(spaceId, conversationId, message, !pinned),
  };
}
