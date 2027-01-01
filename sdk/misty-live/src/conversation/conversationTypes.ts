import type { AgentSubagent, AiProgressItem } from "@misty/agent-kit/runs/invocationTypes";
type GlobalAiCitationKind =
  | "space"
  | "note"
  | "message"
  | "conversation"
  | "library"
  | "folder"
  | "file"
  | "agent"
  | "action";

export interface GlobalAiCitation {
  id: string;
  title: string;
  href: string;
  kind: GlobalAiCitationKind;
}

export interface GlobalAiMessage {
  invocationId?: string;
  id: string;
  role: "user" | "assistant";
  mode: "ask";
  content: string;
  createdAt: string;
  state?: "pending" | "streaming" | "completed" | "failed" | "canceled";
  retryable?: boolean;
  activity?: string;
  progress?: AiProgressItem[];
  attachments?: MistyImageAttachment[];
  citations?: GlobalAiCitation[];
  subagents?: AgentSubagent[];
  source?: "goal_continuation" | "continuation" | "by_itself";
  compactedAfter?: boolean;
  usage?: MessageUsage;
  model?: string;
  durationMs?: number;
  folderGrants?: FolderGrant[];
  rating?: "good" | "bad";
  reactions?: string[];
  reasoning?: string;
  author?: MessageAuthor;
  runBy?: string;
  stoppedBy?: string;
  notes?: string[];
}

export interface MessageAuthor {
  id: string;
  name: string;
  mine: boolean;
  avatarVersion?: number;
}

export interface FolderGrant {
  id: string;
  path?: string;
  message: string;
  toolCallId?: string;
  toolName?: string;
  dir?: string;
  status: "pending" | "granted" | "declined";
}

export interface MessageUsage {
  input?: number;
  output?: number;
  cacheRead?: number;
  cacheWrite?: number;
  used?: number;
  window?: number;
  reasoning?: number;
  costUsd?: number;
}

export interface MistyImageAttachment {
  /** Empty when only its name is known here. */
  id: string;
  name: string;
  mimeType: string;
  byteSize: number;
  width: number;
  height: number;
  previewUrl: string;
  progress?: number;
  state: "preparing" | "uploading" | "ready" | "failed";
  error?: string;
}

export interface GlobalAiConversation {
  agentId?: string;
  folderId?: string;
  id: string;
  title: string;
  spaceId?: string;
  createdAt: string;
  updatedAt: string;
  archivedAt?: string;
  dm?: boolean;
  threadOf?: string;
  side?: boolean;
  modelId?: string;
  reasoningEffort?: "" | "low" | "medium" | "high" | "xhigh";
  messages: GlobalAiMessage[];
  messageBeforeSeq?: number;
  hasOlderMessages?: boolean;
  remote: boolean;
}
