import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type {
  AiInvocationEvent,
  EngineTodo,
} from "@/features/agents/runs/invocations/invocation_types";
import type { Item, ItemDelta } from "@/features/agents/turns/turn_item_types";

export interface AgentThreadRow {
  id: string;
  promoted_project_id?: string;
  space_id: string;
  conversation_id: string;
  maker_user_id: string;
  main: boolean;
  open: boolean;
  imported?: boolean;
  importing?: boolean;
  title: string | null;
  title_by: string | null;
  session_version: number;
  last_seq: number;
  read_seq: number;
  lease_user_id: string | null;
  run_message_id?: string | null;
  run_sender_user_id?: string | null;
  active_turn_id?: string | null;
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
  kind: "person" | "agent" | "move" | "report" | "comment";
  reply_to: string | null;
  body: unknown;
  client_nonce?: string;
  turn_nonce?: string;
  to_turn_nonce?: string;
  folder_version?: number;
  created_at: string;
  edited_at: string | null;
  stopped_by: string | null;
}

export interface AgentQueueEntryRow {
  revision?: string;
  id: string;
  thread_id: string;
  sender_user_id: string;
  position: number;
  body: unknown;
  client_nonce: string;
  created_at: string;
  edited_at: string | null;
  target_device_id?: string | null;
  host_only?: boolean;
  target_pinned?: boolean;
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
  body: unknown;
  version: number;
}

export interface ThreadPlace {
  spaceId: string;
  channelId: string;
  projectId: string;
  agentId: string;
  threadId: string;
}

export interface CoreTaskRef {
  taskId: string;
  coreSpaceId: string;
  requestedBy: string;
  requestedByUserId?: string;
}

export interface PersonBody {
  v: 1;
  text: string;
  coreTask?: CoreTaskRef;
}

export type StoredTurnMessage = Omit<
  GlobalAiMessage,
  | "id"
  | "appRequest"
  | "screenRequest"
  | "folderGrants"
  | "artifact"
  | "author"
  | "runBy"
  | "stoppedBy"
>;

export interface StoredEngineV1 {
  thinking?: string;
  todos?: EngineTodo[];
  todosNote?: string;
}

export interface TurnBodyV1 {
  v: 1;
  invocationId: string;
  message: StoredTurnMessage;
  engine?: StoredEngineV1;
  liveSeq: number;
  done: boolean;
}

export interface TurnBody {
  v: 2;
  invocationId: string;
  message: StoredTurnMessage;
  items: Item[];
  liveSeq: number;
  done: boolean;
}

export interface SessionBody {
  v: 1;
  engine: string;
  sessionId: string;
  deviceId: string;
}

export interface LiveBodyV1 {
  v: 1;
  seq: number;
  invocationId: string;
  createdAt: string;
  events: AiInvocationEvent[];
}

export interface LiveBody {
  v: 2;
  seq: number;
  invocationId: string;
  createdAt: string;
  events: AiInvocationEvent[];
  upserts: Item[];
  deltas: ItemDelta[];
}

export interface LiveBatch {
  seq: number;
  events: AiInvocationEvent[];
  upserts?: Item[];
  deltas?: ItemDelta[];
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
  seq: number;
  batches: LiveBatch[];
  replyTo?: string;
}

export interface PendingSend {
  fromComposer?: boolean;
  nonce: string;
  text: string;
  createdAt: string;
  failed?: string;
}
