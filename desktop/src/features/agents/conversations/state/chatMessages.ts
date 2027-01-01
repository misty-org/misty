import { createContext, useContext } from "react";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";

/** The messages of the chat on screen, for the panels beside it. */
export const ChatMessages = createContext<readonly GlobalAiMessage[]>([]);

export const useChatMessages = () => useContext(ChatMessages);

/** The chat on screen, for links inside its messages. */
export const ChatId = createContext("");

export const useChatId = () => useContext(ChatId);
