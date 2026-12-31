export type ItemStatus =
  "pending" | "running" | "waiting" | "completed" | "failed" | "cancelled" | "interrupted";

export type InputIntent = "turn_start" | "queued_turn" | "steer" | "promoted_queued_to_steer";

export interface NativeRef {
  strength: "strong" | "weak";
  id: string;
}

export interface Attachment {
  name: string;
  mime?: string | null;
  path?: string | null;
}

export type PlanReviewState =
  | { state: "draft" }
  | { state: "waiting"; requestId: string }
  | { state: "approved"; byUser?: string | null }
  | { state: "keep_planning"; note?: string | null; byUser?: string | null }
  | { state: "superseded" };

export type TodoStatus = "pending" | "running" | "waiting" | "completed" | "failed";

export interface TodoStep {
  id: string;
  text: string;
  status: TodoStatus;
  note?: string | null;
  depth: number;
}

export type FileChangeKind = "add" | "update" | "delete" | "move";

export interface FileChangeDetail {
  path: string;
  kind: FileChangeKind;
  moveTo?: string | null;
  diff?: string | null;
}

export interface SearchResult {
  title?: string | null;
  location: string;
  snippet?: string | null;
}

export interface QuestionOption {
  id?: string | null;
  label: string;
  description?: string | null;
  preview?: string | null;
}

export interface Question {
  id: string;
  header?: string | null;
  question: string;
  options: QuestionOption[];
  multiple: boolean;
  freeText: boolean;
}

export type RequestKind =
  "command" | "file-read" | "file-change" | "mcp-elicitation" | "permission";

export type ApprovalDecision =
  | { decision: "allow_once" }
  | { decision: "allow_thread" }
  | { decision: "allow_always" }
  | { decision: "deny" }
  | { decision: "deny_with_note"; note: string }
  | { decision: "cancel" };

export interface ApprovalOption {
  warning?: string;
  id: string;
  label: string;
  kind:
    "allow_once" | "allow_only_once" | "allow_always" | "reject_once" | "reject_always" | "other";
}

export type ApprovalAnswer = ApprovalDecision & { byUser: string; atMs: number };

export type FailureClass =
  | "usage_limit"
  | "cap_reached"
  | "provider_error"
  | "transport_error"
  | "permission_error"
  | "validation_error"
  | "sign_in_needed"
  | "unknown";

export interface Failure {
  class: FailureClass;
  message: string;
  code?: string | null;
  retryable?: boolean | null;
  resetAtMs?: number | null;
}

export interface Retry {
  attempt: number;
  maxAttempts?: number | null;
  atMs?: number | null;
}

export type ItemBody =
  | {
      type: "user_message";
      text: string;
      attachments: Attachment[];
      intent: InputIntent;
      sender?: string | null;
    }
  | { type: "assistant_message"; text: string; streaming: boolean }
  | { type: "reasoning"; text: string; streaming: boolean }
  | {
      type: "proposed_plan";
      planId: string;
      markdown: string;
      streaming: boolean;
      review: PlanReviewState;
    }
  | { type: "todo_list"; steps: TodoStep[]; explanation?: string | null }
  | {
      type: "command";
      command: string;
      cwd?: string | null;
      output?: string | null;
      outputTruncated: boolean;
      exitCode?: number | null;
      failedOutput: boolean;
    }
  | {
      type: "file_change";
      path: string;
      changes: FileChangeDetail[];
      additions?: number | null;
      deletions?: number | null;
      diff?: string | null;
    }
  | { type: "file_read"; path: string; range?: [number, number] | null }
  | {
      type: "search";
      kind: "files" | "web" | "grep";
      queries: string[];
      results: SearchResult[];
    }
  | {
      type: "tool";
      name: string;
      server?: string | null;
      input: unknown;
      output?: unknown;
      pictures: string[];
    }
  | {
      type: "approval_request";
      requestId: string;
      kind: RequestKind;
      prompt: string;
      reason?: string | null;
      options: ApprovalOption[];
      targetItem?: string | null;
      answer?: ApprovalAnswer | null;
    }
  | {
      type: "input_request";
      requestId: string;
      questions: Question[];
      answers?: unknown;
      byUser?: string | null;
      answeredByUserId?: string | null;
      answeredByName?: string | null;
    }
  | {
      type: "checkpoint";
      checkpointId: string;
      files: { path: string; before?: string | null; after?: string | null }[];
    }
  | {
      type: "compaction";
      beforeTokens?: number | null;
      afterTokens?: number | null;
      summary?: string | null;
    }
  | {
      type: "subagent";
      subagentId: string;
      prompt: string;
      progress?: string | null;
      result?: string | null;
    }
  | { type: "interrupt_request"; byUser: string; unresponsiveAtMs?: number | null }
  | { type: "interrupt_result"; message: string }
  | { type: "notice"; level: "info" | "warning" | "error"; message: string }
  | { type: "error"; failure: Failure; retry?: Retry | null }
  | { type: "html_render"; html: string; title?: string | null; height?: number | null }
  | { type: "mcp_app"; server: string; appUri: string; toolName: string; state: unknown }
  | {
      type: "secret_card";
      reference: string;
      provider: string;
      label: string;
      redacted: boolean;
    }
  | { type: "citation"; sourceId: string; quote: string; location?: string | null }
  | {
      type: "handoff";
      fromEngine: string;
      toEngine: string;
      summary: string;
      contextTokens?: number | null;
    };

export type ItemType = ItemBody["type"];

export interface ItemBase {
  id: string;
  threadId: string;
  turnId: string;
  parentId?: string | null;
  ordinal: number;
  status: ItemStatus;
  title?: string | null;
  startedAtMs?: number | null;
  completedAtMs?: number | null;
  native?: NativeRef | null;
}

export type Item = ItemBase & ItemBody;

export type ItemOf<T extends ItemType> = ItemBase & Extract<ItemBody, { type: T }>;

export type DeltaField = "text" | "reasoning" | "output" | "plan_markdown";

export interface ItemDelta {
  itemId: string;
  field: DeltaField;
  chunk: string;
}

export type TurnStatus =
  "starting" | "running" | "waiting" | "completed" | "interrupted" | "cancelled" | "failed";

export interface TokenUsage {
  inputUncached: number;
  inputCached: number;
  cacheWrite: number;
  output: number;
  reasoning: number;
  total: number;
  contextUsed?: number | null;
  contextWindow?: number | null;
  costUsd?: number | null;
}

export interface TurnRecord {
  threadId: string;
  turnId: string;
  status: TurnStatus;
  sender?: string | null;
  native?: unknown;
  startedAtMs?: number | null;
  endedAtMs?: number | null;
  waitingOn?: string | null;
  usage?: TokenUsage | null;
}

export interface LimitWindow {
  id: string;
  kind: string;
  label?: string | null;
  usedPercent: number;
  windowSeconds?: number | null;
  resetsAt?: number | null;
  status?: string | null;
}

export type TerminalOutcome =
  | { outcome: "completed" }
  | { outcome: "interrupted" }
  | { outcome: "cancelled" }
  | { outcome: "failed"; failure: Failure };

export type TurnTerminal = TerminalOutcome & {
  threadId: string;
  turnId: string;
  disposition: "reusable" | "broken";
  promptDropped: boolean;
};

export type EngineOutput =
  | { type: "session_updated"; data: Record<string, unknown> }
  | { type: "turn_updated"; data: TurnRecord }
  | { type: "item_upserted"; data: Item }
  | { type: "item_delta"; data: ItemDelta }
  | {
      type: "steer_updated";
      data: { messageItem: string; status: "pending" | "completed" | "cancelled" };
    }
  | { type: "usage_updated"; data: TokenUsage }
  | { type: "limits_updated"; data: LimitWindow[] }
  | { type: "background_work"; data: { pending: number } }
  | { type: "terminal"; data: TurnTerminal };
