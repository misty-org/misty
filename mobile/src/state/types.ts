import type { ServerConversation } from "@misty/agent-kit/conversation/conversationsApi";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import type { EngineId } from "@misty/agent-kit/engines/engineNames";
import type { QueuedMessage } from "@misty/agent-kit/host/queuedMessages";

// Shapes mirrored from the computers and server APIs.

/** `main` is the one that runs what isn't sent to another. */
export type Computer = { id: string; name: string; online: boolean; lastSeen?: string; main?: boolean };
export type Workspace = {
  id: string;
  name: string;
  computerId: string;
  /** The Space it is in. One without it shows in every Space until its owner puts it in one. */
  spaceId?: string;
  /** What a Space the person left was called. What they kept from it can be read, and brought back into another Space. */
  leftSpace?: string;
};

export type Conversation = ServerConversation & {
  engine_id: EngineId;
  /** The newest requests and what the agent did for them, oldest first. */
  turns: ConversationTurn[];
  /** Messages that wait for the computer, in the order they will run. */
  queued: QueuedMessage[];
  /** `turns` was read from the server. Until then it holds what the phone kept. */
  loaded?: boolean;
  /** There are turns before these. */
  earlier?: boolean;
  /** Why it couldn't be read. */
  problem?: string;
  branch?: string;
  added?: number;
  removed?: number;
};
