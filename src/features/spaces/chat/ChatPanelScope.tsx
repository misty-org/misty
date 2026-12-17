import { useState, type ReactNode } from "react";
import { readAPISessionGeneration } from "@/api/client/session";
import { ChatPanelContext, createChatSidePanel } from "./chat_side_panel_store";

// The dock and a full tab may show different channels side by side. Opening a
// thread or pins must affect just the surface that received the interaction.
export function ChatPanelScope({
  spaceId,
  conversationId,
  children,
}: {
  spaceId: string;
  conversationId: string;
  children: ReactNode;
}) {
  const scope = JSON.stringify([readAPISessionGeneration(), spaceId, conversationId]);
  return <Panel key={scope}>{children}</Panel>;
}

function Panel({ children }: { children: ReactNode }) {
  const [store] = useState(createChatSidePanel);
  return <ChatPanelContext.Provider value={store}>{children}</ChatPanelContext.Provider>;
}
