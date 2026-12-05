import { createContext, useContext, type ReactNode } from "react";
import { useConfirmDelete, type ConfirmDeleteOptions } from "@misty/ui";

const MessageDeleteContext = createContext<
  ((options: ConfirmDeleteOptions) => Promise<boolean>) | null
>(null);

export function useMessageDelete() {
  return useContext(MessageDeleteContext);
}

export function MessageDeleteHost({ children }: { children: ReactNode }) {
  const outer = useContext(MessageDeleteContext);
  const { confirm, dialog } = useConfirmDelete();
  if (outer) return children;
  return (
    <MessageDeleteContext.Provider value={confirm}>
      {children}
      {dialog}
    </MessageDeleteContext.Provider>
  );
}
