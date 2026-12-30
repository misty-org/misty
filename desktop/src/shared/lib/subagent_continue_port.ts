import type { Item } from "@misty/work/turns/turn_item_types";
import type { TurnHelper } from "@misty/work/turns/turn_items";
import { createPort } from "./seams";

export interface SubagentContinueInput {
  sourceConversationId: string;
  parentRunId?: string;
  helper: TurnHelper;
  /** Raw subagent item from the turn items store, when loaded. */
  subagentItem?: Item;
  /** Raw child step items belonging to this subagent, when loaded. */
  childItems?: Item[];
  /** Captured child subagent session or thread ID, when known. */
  subagentSessionId?: string;
}

export interface SubagentContinueOutcome {
  threadId: string;
  reused: boolean;
  mode: "subagent_native_fork" | "native_immediate" | "native_on_next_turn" | "seeded";
  note?: string;
}

/** Promotes a finished Claude or Codex subagent into an independent nested Build chat. */
export const subagentContinuePort = createPort<{
  canContinue(conversationId: string): boolean;
  continueAsChat(input: SubagentContinueInput): Promise<SubagentContinueOutcome>;
}>("Subagent continue as chat");
