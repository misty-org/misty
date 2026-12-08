import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type { EngineTurn } from "@/features/agents/conversations/view/engine/engine_turn_store";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";

export interface AgentThreadRow {
  id: string;
  space_id: string;
  conversation_id: string;
  maker_user_id: string;
  main: boolean;
  open: boolean;
  epoch: number | null;
  sealed: string | null;
  session_version: number;
  last_seq: number;
  read_seq: number;
  lease_user_id: string | null;
  queued: number;
  members: string[];
  created_at: string;
  updated_at: string;
}

export interface AgentThreadMessageRow {
  id: string;
  seq: number;
  thread_id: string;
  sender_user_id: string;
  runner_user_id: string | null;
  kind: "person" | "agent" | "move";
  reply_to: string | null;
  epoch: number | null;
  sealed: string | null;
  client_nonce?: string;
  turn_nonce?: string;
  to_turn_nonce?: string;
  folder_version?: number;
  created_at: string;
  edited_at: string | null;
  stopped_by: string | null;
}

export interface AgentQueueEntryRow {
  id: string;
  thread_id: string;
  sender_user_id: string;
  position: number;
  epoch: number;
  sealed: string;
  client_nonce: string;
  created_at: string;
  edited_at: string | null;
}

export interface AgentThreadPin {
  message: AgentThreadMessageRow;
  pinned_by: string;
  pinned_at: string;
}

export interface AgentSent {
  message?: AgentThreadMessageRow;
  lease: boolean;
  queued?: AgentQueueEntryRow;
}

export interface AgentTurnStored {
  message: AgentThreadMessageRow;
  lease: boolean;
}

export interface AgentThreadSessionRow {
  epoch: number | null;
  sealed: string | null;
  version: number;
}

export interface ThreadPlace {
  spaceId: string;
  channelId: string;
  projectId: string;
  agentId: string;
  threadId: string;
}

export interface ThreadMetaBody {
  v: 1;
  title: string;
}

export interface PersonBody {
  v: 1;
  text: string;
}

export type StoredTurnMessage = Omit<
  GlobalAiMessage,
  "id" | "appRequest" | "screenRequest" | "folderGrants" | "artifact" | "author" | "runBy" | "stoppedBy"
>;

export interface TurnBody {
  v: 1;
  invocationId: string;
  message: StoredTurnMessage;
  engine?: EngineTurn;
  liveSeq: number;
  done: boolean;
}

export interface SessionBody {
  v: 1;
  engine: string;
  sessionId: string;
  deviceId: string;
}

export interface LiveBody {
  v: 1;
  seq: number;
  invocationId: string;
  createdAt: string;
  events: AiInvocationEvent[];
}

export interface OpenedMessage {
  row: AgentThreadMessageRow;
  nonce: string;
  text?: string;
  turn?: TurnBody;
  failed?: boolean;
}

export interface OpenedQueueEntry {
  row: AgentQueueEntryRow;
  text: string;
  failed?: boolean;
}

export interface LiveTurn {
  nonce: string;
  invocationId: string;
  userId: string;
  mine: boolean;
  message: GlobalAiMessage;
  engine?: EngineTurn;
  seq: number;
  batches: { seq: number; events: AiInvocationEvent[] }[];
  replyTo?: string;
}

export interface PendingSend {
  nonce: string;
  text: string;
  createdAt: string;
  failed?: string;
}
