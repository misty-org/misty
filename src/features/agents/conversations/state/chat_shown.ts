import { createContext, useContext } from "react";
import { useWorkspaceViewShown } from "@/features/app-windows";

export const ChatShownContext = createContext(true);

export function useChatShown(): boolean {
  const viewShown = useWorkspaceViewShown();
  const chatShown = useContext(ChatShownContext);
  return viewShown && chatShown;
}
