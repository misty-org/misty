import { useChatUnread } from "@/features/spaces/chat/sidebar/use_chat_unread";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
export function useShellUnread() {
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  const activeSpaceId = id && space?.id === id ? id : "";
  return useChatUnread(activeSpaceId, !id || space?.id === id);
}
