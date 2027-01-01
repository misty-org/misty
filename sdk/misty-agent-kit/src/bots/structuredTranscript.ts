import type { ConversationAuthorRole } from "@misty-ui/shared/conversation";
import { messageUsage } from "../conversation/chatUsage";
import { withFailure } from "../conversation/failureSummary";
import type { GlobalAiMessage } from "../conversation/conversationTypes";
import type { AiProgressItem } from "../runs/invocationTypes";
import type { ApprovalDecision, Item, RequestKind, TokenUsage } from "../turns/turnItemTypes";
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

const stripAnsiNoise = (text: string) => text.replace(ANSI_CSI_OSC_RE, "");

export interface StructuredRunEvent {
  run_id: string;
  seq: number;
  kind: string;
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

interface StructuredTranscriptInput {
  conversationId: string;
  viewerUserId: string;
  /** Who wrote the prompt. The run's owner, when it isn't said. */
  author?: { id: string; name: string };
  run: StructuredRunDescriptor;
  events: readonly StructuredRunEvent[];
}

export interface StructuredTranscriptResult {
  /** The prompt and the answer to it. */
  messages: [prompt: GlobalAiMessage, answer: GlobalAiMessage];
  turnItems: Item[];
  createdAt: string;
  updatedAt: string;
}

const asString = (value: unknown) => (typeof value === "string" ? value : undefined);
const sanitizeText = (value: unknown) => stripAnsiNoise(asString(value) ?? "");
const words = (text: string) => text.replace(/\s+/g, "");
const msOf = (iso: string) => Date.parse(iso) || 0;

const decisions = new Set(["allow_once", "allow_thread", "allow_always", "deny", "cancel"]);
const decisionOf = (raw: unknown) =>
  ({ decision: decisions.has(raw as string) ? raw : "allow_once" }) as ApprovalDecision;

function requestKindForTool(tool: string): RequestKind {
  const has = (...names: string[]) => names.some((name) => tool.toLowerCase().includes(name));
  if (has("read", "view")) return "file-read";
  if (has("write", "edit", "patch")) return "file-change";
  return has("bash", "exec", "command") ? "command" : "permission";
}

/** The events in order, each once. */
function orderedEvents(events: readonly StructuredRunEvent[]): StructuredRunEvent[] {
  const bySeq = new Map<string, StructuredRunEvent>();
  for (const event of events) {
    const key = `${event.run_id}:${event.seq}`;
    if (!bySeq.has(key)) bySeq.set(key, event);
  }
  return [...bySeq.values()].sort((a, b) => a.seq - b.seq);
}

/** What a turn's events come to: its two messages, and the steps shown between them. */
export function buildStructuredTranscript({
  conversationId: threadId,
  viewerUserId,
  author,
  run,
  events: recorded,
}: StructuredTranscriptInput): StructuredTranscriptResult {
  const events = orderedEvents(recorded);
  const runId = run.id;
  const createdAt = run.created_at ?? events[0]?.timestamp ?? new Date(0).toISOString();
  const promptUserId = author?.id ?? run.owner_user_id;
  const prompt = stripAnsiNoise(run.prompt);

  const turnItems: Item[] = [];
  const places = new Map<string, number>();
  /** Adds an item, or replaces the earlier report of it where it stands. */
  const putItem = (item: Item) => {
    const ordinal = places.get(item.id) ?? turnItems.length;
    places.set(item.id, ordinal);
    turnItems[ordinal] = { ...item, threadId, turnId: runId, ordinal };
  };
  const at = { threadId, turnId: runId, ordinal: 0 };
  const steps = recordedSteps(events);

  putItem({
    ...at,
    id: `item:${runId}:prompt`,
    status: "completed",
    startedAtMs: msOf(createdAt) || undefined,
    type: "user_message",
    text: prompt,
    attachments: (run.files ?? []).map(({ name, mime }) => ({ name, mime })),
    intent: "turn_start",
    sender: promptUserId,
  });

  let state: NonNullable<GlobalAiMessage["state"]> = "pending";
  let model: string | undefined;
  let usage: GlobalAiMessage["usage"];
  let updatedAt = events.at(-1)?.timestamp ?? createdAt;
  let finalText = "";
  let failure = "";
  /** What the agent wrote or thought, in its place between its steps. `whole` replaces what it said before. */
  const say = (
    type: "assistant_message" | "reasoning",
    partId: string | undefined,
    text: string,
    whole = false,
  ) => {
    const name = `item:${runId}:${type === "reasoning" ? type : "text"}`;
    const id = partId ? `${name}:${partId}` : undefined;
    const last = turnItems.at(-1);
    const known = id
      ? turnItems.find((item) => item.id === id)
      : last?.type === type && !last.parentId
        ? last
        : undefined;
    if (known?.type === type) known.text = whole ? text : known.text + text;
    else
      putItem({
        ...at,
        id: id ?? `${name}:${turnItems.length}`,
        status: "running",
        type,
        text,
        streaming: true,
      });
  };

  for (const { kind, payload, seq, timestamp } of events) {
    const atMs = msOf(timestamp) || undefined;
    switch (kind) {
      case "running": {
        state = "streaming";
        model = asString(payload.model) ?? model;
        break;
      }
      case "reasoning_delta": {
        const text = sanitizeText(payload.delta ?? payload.text);
        if (text) say("reasoning", asString(payload.item_id), text);
        break;
      }
      case "text_delta": {
        const text = sanitizeText(payload.delta ?? payload.text);
        if (!text) break;
        say("assistant_message", asString(payload.item_id), text);
        state = "streaming";
        break;
      }
      case "message": {
        say("assistant_message", asString(payload.item_id), sanitizeText(payload.text), true);
        state = "streaming";
        break;
      }
      case "tool_call": {
        const id = asString(payload.item_id) ?? `tool:${runId}:${seq}`;
        // The step itself was recorded too, and says more.
        if (steps.has(id)) break;
        const error = sanitizeText(payload.error);
        const result = payload.result;
        putItem({
          ...at,
          id,
          status: error ? "failed" : "completed",
          startedAtMs: atMs,
          completedAtMs: atMs,
          native: { strength: "weak", id },
          type: "tool",
          name: asString(payload.tool) ?? "tool",
          input: payload.arguments ?? null,
          output: error
            ? { isError: true, content: error }
            : typeof result === "string"
              ? stripAnsiNoise(result)
              : result,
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
        const requestId = asString(payload.approval_id) ?? `apr:${runId}:${seq}`;
        const tool = asString(payload.tool) ?? "permission";
        state = "streaming";
        putItem({
          ...at,
          id: `approval:${requestId}`,
          status: "waiting",
          startedAtMs: atMs,
          type: "approval_request",
          requestId,
          kind: requestKindForTool(tool),
          prompt: sanitizeText(payload.summary) || `Approve ${tool}`,
          options: [
            { id: "allow_once", label: "Allow once", kind: "allow_once" },
            { id: "deny", label: "Deny", kind: "reject_once" },
          ],
          answer: null,
        });
        break;
      }
      case "approval_decision": {
        const asked = turnItems[places.get(`approval:${asString(payload.approval_id)}`) ?? -1];
        if (asked?.type !== "approval_request") break;
        putItem({
          ...asked,
          status: "completed",
          completedAtMs: atMs,
          answer: {
            ...decisionOf(payload.decision),
            byUser: asString(payload.actor_user_id) ?? run.owner_user_id,
            atMs: atMs ?? 0,
          },
        });
        break;
      }
      case "completed":
      case "failed":
      case "canceled": {
        state = kind;
        updatedAt = timestamp;
        if (kind === "completed") {
          model = asString(payload.model) ?? model;
          finalText = sanitizeText(payload.text) || finalText;
        }
        if (kind === "failed") failure = sanitizeText(payload.error ?? payload.message) || failure;
        break;
      }
    }
  }

  const over = state !== "pending" && state !== "streaming";
  // The whole answer replaces what was streamed when that doesn't hold it.
  if (finalText.trim() && !words(answerOf(turnItems)).includes(words(finalText))) {
    const kept = turnItems.filter((item) => item.type !== "assistant_message" || item.parentId);
    turnItems.splice(0, turnItems.length, ...kept);
    say("assistant_message", "answer", finalText.trim(), true);
  }
  for (const item of turnItems) {
    if ((item.type !== "assistant_message" && item.type !== "reasoning") || item.parentId) continue;
    item.streaming = state === "streaming";
    if (state === "completed") {
      item.status = "completed";
      item.completedAtMs = msOf(updatedAt) || undefined;
    }
  }
  const answer = answerOf(turnItems);
  const progress = turnItems.flatMap((item): AiProgressItem[] => {
    const step = item.parentId ? null : stepToProgress(item);
    return step ? [step] : [];
  });

  return {
    messages: [
      {
        id: `prompt:${runId}`,
        role: "user",
        mode: "ask",
        content: prompt,
        createdAt,
        state: "completed",
        source: run.by_itself ? "by_itself" : undefined,
        attachments: run.files?.map(({ name, mime, size }) => ({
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
          name: author?.name ?? "You",
          mine: promptUserId === viewerUserId,
        },
      },
      {
        id: `msg:${runId}:assistant`,
        role: "assistant",
        mode: "ask",
        invocationId: runId,
        content: failure ? withFailure(answer, failure) : answer,
        createdAt: updatedAt,
        state,
        model,
        usage,
        durationMs: (over && Math.max(0, msOf(updatedAt) - msOf(createdAt))) || undefined,
        progress: progress.length ? progress : undefined,
        reasoning: reasoningOf(turnItems) || undefined,
      },
    ],
    turnItems: over ? closedItems(turnItems, state === "completed") : turnItems,
    createdAt,
    updatedAt,
  };
}
