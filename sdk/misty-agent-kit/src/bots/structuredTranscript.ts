import {
  isOutgoingConversationMessage,
  type ConversationAuthor,
  type ConversationAuthorRole,
  type ConversationDeliveryState,
} from "@misty-ui/shared/conversation";
import { messageUsage } from "@misty/live/conversation/chatUsage";
import { withFailure } from "@misty/live/conversation/failureSummary";
import type { GlobalAiConversation, GlobalAiMessage } from "@misty/live/conversation/conversationTypes";
import type { AiProgressItem } from "../runs/invocationTypes";
import type {
  ApprovalAnswer,
  ApprovalDecision,
  Item,
  ItemOf,
  RequestKind,
  TokenUsage,
} from "../turns/turnItemTypes";
import {
  closedItems,
  itemEvent,
  readRecordedItem,
  recordedSteps,
  usageEvent,
} from "../turns/recordedItems";
import { answerOf, reasoningOf, stepToProgress } from "../turns/turnItems";

const ANSI_CSI_OSC_RE =
  // eslint-disable-next-line no-control-regex
  /\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]|\r/g;

const RAW_TERMINAL_EVENT_KINDS = new Set([
  "pty_output",
  "pty_chunk",
  "terminal_chunk",
  "raw_terminal",
  "raw_ansi",
  "cli_prompt",
  "shell_prompt",
]);

export function stripAnsiNoise(text: string): string {
  return text.replace(ANSI_CSI_OSC_RE, "");
}

export interface StructuredRunEvent {
  run_id: string;
  seq: number;
  kind: string;
  duplicate?: boolean;
  timestamp: string;
  payload: Record<string, unknown>;
}

export interface StructuredRunDescriptor {
  id: string;
  request_id?: string;
  server_id?: string;
  owner_user_id: string;
  actor_kind?: ConversationAuthorRole;
  session_id: string;
  workspace_id?: string;
  device_id?: string;
  prompt: string;
  /** What was attached. Only the computer that ran the turn has the files themselves. */
  files?: { name: string; mime: string; size: number }[];
  created_at?: string;
  /** The chat went on by itself, so nobody typed the prompt. */
  by_itself?: boolean;
}

export interface StructuredApprovalRecord {
  approvalId: string;
  tool: string;
  summary: string;
  ownerUserId?: string;
  revision?: number;
  status: "pending" | "decided";
  decision?: string;
  actorUserId?: string;
  requestedAt: string;
  decidedAt?: string;
}

export interface StructuredTranscriptInput {
  sessionId: string;
  title: string;
  viewerUserId: string;
  promptAuthor?: {
    id: string;
    name: string;
    role?: ConversationAuthorRole;
  };
  run: StructuredRunDescriptor;
  events: readonly StructuredRunEvent[];
  defaultAssistant?: {
    id?: string;
    name?: string;
    role?: "agent" | "bot";
    engine?: string;
  };
}

export interface StructuredTranscriptResult {
  conversation: GlobalAiConversation;
  turnItems: Item[];
  events: StructuredRunEvent[];
  dedupedCount: number;
  approvals: StructuredApprovalRecord[];
  deliveryState: ConversationDeliveryState;
  assistantAuthor: ConversationAuthor;
  agentProfile: { id: string; name: string; engine: string };
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

function asNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function sanitizeText(value: unknown): string {
  const raw = asString(value);
  if (!raw) return "";
  return stripAnsiNoise(raw);
}

const words = (text: string) => text.replace(/\s+/g, "");

function parseTimestampMs(iso: string | undefined): number {
  if (!iso) return 0;
  const parsed = Date.parse(iso);
  return Number.isFinite(parsed) ? parsed : 0;
}

function normalizeDecision(raw: string | undefined): ApprovalDecision {
  switch (raw) {
    case "allow_once":
      return { decision: "allow_once" };
    case "allow_thread":
      return { decision: "allow_thread" };
    case "allow_always":
      return { decision: "allow_always" };
    case "deny":
      return { decision: "deny" };
    case "cancel":
      return { decision: "cancel" };
    default:
      return { decision: "allow_once" };
  }
}

function requestKindForTool(tool: string): RequestKind {
  const lower = tool.toLowerCase();
  if (lower.includes("read") || lower.includes("view")) return "file-read";
  if (lower.includes("write") || lower.includes("edit") || lower.includes("patch"))
    return "file-change";
  if (lower.includes("bash") || lower.includes("exec") || lower.includes("command"))
    return "command";
  return "permission";
}

/**
 * Deduplicates normalized structured run events by `(run_id, seq)` and rejects
 * raw terminal / ANSI noise events so Workspace and Bot surfaces share one
 * clean structured event stream.
 */
export function normalizeStructuredRunEvents(events: readonly StructuredRunEvent[]): {
  events: StructuredRunEvent[];
  dedupedCount: number;
} {
  const seen = new Set<string>();
  const normalized: StructuredRunEvent[] = [];
  let dedupedCount = 0;

  for (const event of events) {
    if (RAW_TERMINAL_EVENT_KINDS.has(event.kind)) continue;
    const key = `${event.run_id}:${event.seq}`;
    if (seen.has(key)) {
      dedupedCount += 1;
      continue;
    }
    seen.add(key);
    normalized.push(event);
  }

  normalized.sort((a, b) => a.seq - b.seq);
  return { events: normalized, dedupedCount };
}

/**
 * Maps a structured run and its normalized event stream into the exact
 * `GlobalAiConversation`, `TurnItems` (`Item[]`), and `AgentProfile` consumed
 * by `AgentConversationTranscript` / `AgentConversationView` / `AgentMessage`.
 */
export function buildStructuredTranscript(
  input: StructuredTranscriptInput,
): StructuredTranscriptResult {
  const { events, dedupedCount } = normalizeStructuredRunEvents(input.events);
  const runId = input.run.id;
  const threadId = input.sessionId;
  const firstTimestamp = input.run.created_at ?? events[0]?.timestamp ?? new Date(0).toISOString();
  const lastTimestamp = events[events.length - 1]?.timestamp ?? firstTimestamp;

  const promptRole: ConversationAuthorRole =
    input.promptAuthor?.role ?? input.run.actor_kind ?? "human";
  const promptUserId = input.promptAuthor?.id ?? input.run.owner_user_id;
  const promptName = input.promptAuthor?.name ?? "You";
  const promptMine = isOutgoingConversationMessage(
    { role: promptRole, userId: promptUserId },
    input.viewerUserId,
  );

  const turnItems: Item[] = [];
  const pushItem = (make: (ordinal: number) => Item) => {
    turnItems.push(make(turnItems.length));
  };
  const places = new Map<string, number>();
  /** Adds an item, or replaces the earlier report of it where it stands. */
  const putItem = (item: Item) => {
    const ordinal = places.get(item.id) ?? turnItems.length;
    places.set(item.id, ordinal);
    turnItems[ordinal] = { ...item, threadId, turnId: runId, ordinal };
  };
  const steps = recordedSteps(events);

  const cleanPrompt = stripAnsiNoise(input.run.prompt);
  pushItem((ordinal) => ({
    id: `item:${runId}:prompt`,
    threadId,
    turnId: runId,
    ordinal,
    status: "completed",
    startedAtMs: parseTimestampMs(firstTimestamp) || undefined,
    type: "user_message",
    text: cleanPrompt,
    attachments: (input.run.files ?? []).map(({ name, mime }) => ({ name, mime })),
    intent: "turn_start",
    sender: promptUserId,
  }));

  const approvals = new Map<string, StructuredApprovalRecord>();
  const approvalItemIndex = new Map<string, number>();

  let deliveryState: ConversationDeliveryState = "accepted";
  let messageState: NonNullable<GlobalAiMessage["state"]> = "pending";
  let provider = input.defaultAssistant?.engine ?? "claude";
  let model: string | undefined;
  let usage: GlobalAiMessage["usage"];
  let finalMessageId = `msg:${runId}:assistant`;
  let finalTimestamp = lastTimestamp;
  let finalText = "";
  let failure = "";
  /** What the agent wrote, one part between two steps. */
  const saying = (messageId: string | undefined, text: string, whole: boolean) => {
    const id = messageId ? `item:${runId}:text:${messageId}` : undefined;
    const last = turnItems.at(-1);
    const known = id
      ? turnItems.find((item) => item.id === id)
      : last?.type === "assistant_message" && !last.parentId
        ? last
        : undefined;
    if (known?.type === "assistant_message") {
      known.text = whole ? text : known.text + text;
      return;
    }
    pushItem((ordinal) => ({
      id: id ?? `item:${runId}:text:${ordinal}`,
      threadId,
      turnId: runId,
      ordinal,
      status: "running",
      type: "assistant_message",
      text,
      streaming: true,
    }));
  };
  /** What the agent thought, in its place between its words and steps. */
  const thinking = (thoughtId: string | undefined, text: string) => {
    const id = thoughtId ? `item:${runId}:reasoning:${thoughtId}` : undefined;
    const last = turnItems.at(-1);
    const known = id
      ? turnItems.find((item) => item.id === id)
      : last?.type === "reasoning" && !last.parentId
        ? last
        : undefined;
    if (known?.type === "reasoning") {
      known.text += text;
      return;
    }
    pushItem((ordinal) => ({
      id: id ?? `item:${runId}:reasoning:${ordinal}`,
      threadId,
      turnId: runId,
      ordinal,
      status: "running",
      type: "reasoning",
      text,
      streaming: true,
    }));
  };
  let assistantAuthor: ConversationAuthor = {
    role: input.defaultAssistant?.role ?? "agent",
    id: input.defaultAssistant?.id ?? `agent:${threadId}`,
    ownerUserId: input.run.owner_user_id,
    name: input.defaultAssistant?.name ?? "Misty",
  };

  for (const event of events) {
    const payload = event.payload ?? {};
    const atMs = parseTimestampMs(event.timestamp) || undefined;

    switch (event.kind) {
      case "accepted": {
        deliveryState = "accepted";
        messageState = "pending";
        break;
      }
      case "running": {
        deliveryState = "streaming";
        messageState = "streaming";
        provider = asString(payload.provider) ?? provider;
        model = asString(payload.model) ?? model;
        break;
      }
      case "reasoning_delta": {
        const chunk = sanitizeText(payload.delta ?? payload.text);
        if (chunk) thinking(asString(payload.item_id), chunk);
        break;
      }
      case "text_delta": {
        const chunk = sanitizeText(payload.delta ?? payload.text);
        if (chunk) {
          saying(asString(payload.item_id), chunk, false);
          deliveryState = "streaming";
          messageState = "streaming";
        }
        break;
      }
      case "message": {
        // A whole message replaces what was streamed of it so far.
        saying(asString(payload.item_id), sanitizeText(payload.text), true);
        deliveryState = "streaming";
        messageState = "streaming";
        break;
      }
      case "tool_call": {
        const itemId = asString(payload.item_id) ?? `tool:${runId}:${event.seq}`;
        // The step itself was recorded too, and says more.
        if (steps.has(itemId)) break;
        const toolName = asString(payload.tool) ?? "tool";
        const args = payload.arguments ?? null;
        const rawResult = payload.result;
        const cleanResult = typeof rawResult === "string" ? stripAnsiNoise(rawResult) : rawResult;
        const errorText = sanitizeText(payload.error);
        const failed = Boolean(errorText);

        putItem({
          id: itemId,
          threadId,
          turnId: runId,
          ordinal: 0,
          status: failed ? "failed" : "completed",
          startedAtMs: atMs,
          completedAtMs: atMs,
          native: { strength: "weak", id: itemId },
          type: "tool",
          name: toolName,
          input: args,
          output: failed ? { isError: true, content: errorText } : cleanResult,
          pictures: [],
        });
        break;
      }
      case itemEvent: {
        const item = readRecordedItem(payload);
        if (item) putItem(item);
        break;
      }
      case usageEvent: {
        const report = payload.usage as TokenUsage | null | undefined;
        if (report && typeof report === "object") usage = messageUsage(report);
        break;
      }
      case "approval_request": {
        const approvalId = asString(payload.approval_id) ?? `apr:${runId}:${event.seq}`;
        const tool = asString(payload.tool) ?? "permission";
        const summary = sanitizeText(payload.summary) || `Approve ${tool}`;
        const ownerUserId = asString(payload.owner_user_id);
        const revision = asNumber(payload.revision);

        approvals.set(approvalId, {
          approvalId,
          tool,
          summary,
          ownerUserId,
          revision,
          status: "pending",
          requestedAt: event.timestamp,
        });

        deliveryState = "needs_input";
        messageState = "streaming";

        const index = turnItems.length;
        approvalItemIndex.set(approvalId, index);
        pushItem((ordinal) => ({
          id: `approval:${approvalId}`,
          threadId,
          turnId: runId,
          ordinal,
          status: "waiting",
          startedAtMs: atMs,
          type: "approval_request",
          requestId: approvalId,
          kind: requestKindForTool(tool),
          prompt: summary,
          options: [
            { id: "allow_once", label: "Allow once", kind: "allow_once" },
            { id: "deny", label: "Deny", kind: "reject_once" },
          ],
          answer: null,
        }));
        break;
      }
      case "approval_decision": {
        const approvalId = asString(payload.approval_id);
        if (!approvalId) break;
        const decisionStr = asString(payload.decision) ?? "allow_once";
        const actorUserId = asString(payload.actor_user_id) ?? input.run.owner_user_id;
        const existing = approvals.get(approvalId);
        if (existing) {
          existing.status = "decided";
          existing.decision = decisionStr;
          existing.actorUserId = actorUserId;
          existing.decidedAt = event.timestamp;
        }
        const idx = approvalItemIndex.get(approvalId);
        if (idx !== undefined) {
          const item = turnItems[idx] as ItemOf<"approval_request">;
          const answer: ApprovalAnswer = {
            ...normalizeDecision(decisionStr),
            byUser: actorUserId,
            atMs: atMs ?? 0,
          };
          turnItems[idx] = {
            ...item,
            status: "completed",
            completedAtMs: atMs,
            answer,
          };
        }
        deliveryState = "streaming";
        break;
      }
      case "completed": {
        deliveryState = "sent";
        messageState = "completed";
        model = asString(payload.model) ?? model;
        finalMessageId = asString(payload.message_id) ?? finalMessageId;
        finalTimestamp = event.timestamp;
        const text = sanitizeText(payload.text);
        if (text) finalText = text;
        const rawAuthor = payload.author as Record<string, unknown> | undefined;
        if (rawAuthor && typeof rawAuthor === "object") {
          const role = asString(rawAuthor.role);
          assistantAuthor = {
            role: role === "bot" ? "bot" : "agent",
            id: asString(rawAuthor.id) ?? assistantAuthor.id,
            ownerUserId: asString(rawAuthor.owner_user_id) ?? assistantAuthor.ownerUserId,
            name: asString(rawAuthor.name) ?? assistantAuthor.name,
          };
        }
        break;
      }
      case "failed": {
        deliveryState = "failed";
        messageState = "failed";
        finalTimestamp = event.timestamp;
        const err = sanitizeText(payload.error ?? payload.message);
        if (err) failure = err;
        break;
      }
      case "canceled": {
        deliveryState = "canceled";
        messageState = "canceled";
        finalTimestamp = event.timestamp;
        break;
      }
      default:
        break;
    }
  }

  const over = messageState !== "pending" && messageState !== "streaming";
  // The whole answer replaces what was streamed when that doesn't hold it.
  if (finalText.trim() && !words(answerOf(turnItems)).includes(words(finalText))) {
    const kept = turnItems.filter((item) => item.type !== "assistant_message" || item.parentId);
    turnItems.splice(0, turnItems.length, ...kept);
    saying("answer", finalText.trim(), true);
  }
  const answered = answerOf(turnItems);
  const answerText = failure ? withFailure(answered, failure) : answered;
  for (const item of turnItems) {
    if (item.type !== "assistant_message" && item.type !== "reasoning") continue;
    if (item.parentId) continue;
    item.streaming = messageState === "streaming";
    if (messageState === "completed") {
      item.status = "completed";
      item.completedAtMs = parseTimestampMs(finalTimestamp) || undefined;
    }
  }
  const progress = turnItems.flatMap((item): AiProgressItem[] => {
    const step = item.parentId ? null : stepToProgress(item);
    return step ? [step] : [];
  });

  const promptMessage: GlobalAiMessage = {
    id: `prompt:${runId}`,
    role: "user",
    mode: "ask",
    content: cleanPrompt,
    createdAt: firstTimestamp,
    state: "completed",
    source: input.run.by_itself ? "by_itself" : undefined,
    attachments: input.run.files?.map(({ name, mime, size }) => ({
      id: "",
      name,
      mimeType: mime,
      byteSize: size,
      width: 0,
      height: 0,
      previewUrl: "",
      state: "ready",
    })),
    author: {
      id: promptUserId,
      name: promptName,
      mine: promptMine,
    },
  };

  const tookMs = Math.max(0, parseTimestampMs(finalTimestamp) - parseTimestampMs(firstTimestamp));
  const assistantMessage: GlobalAiMessage = {
    id: finalMessageId,
    role: "assistant",
    mode: "ask",
    invocationId: runId,
    content: answerText,
    createdAt: finalTimestamp,
    state: messageState,
    model,
    usage,
    durationMs: over ? tookMs || undefined : undefined,
    progress: progress.length ? progress : undefined,
    reasoning: reasoningOf(turnItems) || undefined,
  };

  const conversation: GlobalAiConversation = {
    id: threadId,
    agentId: assistantAuthor.id,
    title: input.title,
    createdAt: firstTimestamp,
    updatedAt: finalTimestamp,
    messages: [promptMessage, assistantMessage],
    remote: true,
  };

  const agentProfile = {
    id: assistantAuthor.id,
    name: assistantAuthor.name,
    engine: provider,
  };

  return {
    conversation,
    turnItems: over ? closedItems(turnItems, deliveryState === "sent") : turnItems,
    events,
    dedupedCount,
    approvals: [...approvals.values()],
    deliveryState,
    assistantAuthor,
    agentProfile,
  };
}
