import { useChatUnread } from "@/features/spaces/chat/sidebar/use_chat_unread";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { useNavigationOwner } from "./shell_modes";
export function useShellUnread() {
  const { account } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  const activeSpaceId = id && space?.id === id ? id : "";
  return useChatUnread(account, activeSpaceId, !id || space?.id === id);
}
