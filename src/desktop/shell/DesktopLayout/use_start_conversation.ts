import { spaceWindow } from "@/features/app-windows";
import { useStartConversation as useStart } from "@/features/spaces/chat/sidebar/use_start_conversation";
export { directMessagePath } from "@/features/spaces/chat/sidebar/use_start_conversation";
export function useStartConversation(owner: string, open: (path: string) => void) {
  return useStart(owner, open, () => spaceWindow().key);
}
