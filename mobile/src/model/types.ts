import type { ServerConversation } from "@misty/work/conversation/conversations_api";
import type { ConversationTurn } from "@misty/work/conversation/saved_turns";
import type { EngineId } from "@misty/work/engines/engine_names";
import type { QueuedMessage } from "@misty/work/host/queued_messages";
import type { RunState } from "@misty/ui-native";

// These mirror the shapes the computers and the server send, so real data can replace the samples
// without touching a screen.

export type Computer = { id: string; name: string; online: boolean; lastSeen?: string };
export type Workspace = { id: string; name: string; computerId: string };
export type Bot = { id: string; name: string; computerId: string; state: RunState; detail: string };

export type Conversation = ServerConversation & {
  engine_id: EngineId;
  /** The newest requests and what the agent did for them, oldest first. */
  turns: ConversationTurn[];
  /** Messages that wait for the computer, in the order they will run. */
  queued: QueuedMessage[];
  /** `turns` was read from the server. Until then it holds what the phone kept. */
  loaded?: boolean;
  /** Why it couldn't be read. */
  problem?: string;
  branch?: string;
  added?: number;
  removed?: number;
};
