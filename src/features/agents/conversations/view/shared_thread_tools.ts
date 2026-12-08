import { createContext } from "react";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";

export interface SharedTurnMove {
  back: boolean;
  reason?: string;
  run(): void;
}

export interface SharedThreadTools {
  createThread?(message: GlobalAiMessage, text: string): void;
  pin?(message: GlobalAiMessage, pinned: boolean): void;
  turnMove?(message: GlobalAiMessage): SharedTurnMove | undefined;
}

export const SharedThreadToolsContext = createContext<SharedThreadTools | null>(null);
