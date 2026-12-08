import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import {
  settleProgress,
  withAnswer,
  withToolEvent,
} from "@/features/agents/progress/progress_timeline";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";

export const endingEvents = new Set(["invocation.completed", "invocation.failed", "invocation.canceled"]);

const livelyEvent = (type: string) =>
  type === "response.delta" ||
  type === "thinking.delta" ||
  type === "assistant.message" ||
  type === "assistant.status" ||
  type === "usage.updated" ||
  type === "notebook.updated" ||
  type === "delegation.updated" ||
  type === "citation" ||
  type.startsWith("tool.") ||
  type.startsWith("engine.") ||
  type.startsWith("helper.") ||
  endingEvents.has(type);

export const sharedEvent = (event: AiInvocationEvent) =>
  livelyEvent(event.type) &&
  event.type !== "engine.title" &&
  event.type !== "engine.mode" &&
  event.type !== "engine.choice";

export function blankTurnMessage(id: string, createdAt: string): GlobalAiMessage {
  return {
    id,
    role: "assistant",
    mode: "ask",
    content: "",
    createdAt,
    state: "pending",
    progress: [],
  };
}

export function reduceTurnMessage(
  message: GlobalAiMessage,
  event: AiInvocationEvent,
): GlobalAiMessage {
  switch (event.type) {
    case "response.delta":
      return {
        ...message,
        content: `${message.content}${event.delta}`,
        state: message.state === "pending" ? "streaming" : message.state,
        activity: undefined,
      };
    case "assistant.message":
      return { ...message, ...withAnswer(message, event.text), state: "streaming", activity: undefined };
    case "assistant.status":
      return { ...message, activity: event.text || event.phase, state: "pending" };
    case "tool.started":
    case "tool.completed":
    case "tool.failed":
    case "tool.detail":
      return { ...message, ...withToolEvent(message, event) };
    case "notebook.updated":
      return { ...message, notebook: event.notebook };
    case "delegation.updated":
      return { ...message, subagents: event.delegation.children };
    case "citation":
      return {
        ...message,
        citations: [
          ...(message.citations ?? []).filter((item) => item.id !== event.citation.id),
          {
            id: event.citation.id,
            title: event.citation.title,
            href: event.citation.href,
            kind: event.citation.kind as NonNullable<GlobalAiMessage["citations"]>[number]["kind"],
          },
        ],
      };
    case "engine.model":
      return event.model ? { ...message, model: event.model } : message;
    case "usage.updated": {
      const previous = message.usage ?? {};
      const pick = (value: number | null | undefined, kept: number | undefined) =>
        typeof value === "number" ? value : kept;
      return {
        ...message,
        usage: {
          input: pick(event.input, previous.input),
          output: pick(event.output, previous.output),
          cacheRead: pick(event.cacheRead, previous.cacheRead),
          cacheWrite: pick(event.cacheWrite, previous.cacheWrite),
          used: pick(event.used, previous.used),
          window: pick(event.window, previous.window),
          reasoning: pick(event.reasoning, previous.reasoning),
          costUsd: pick(event.costUsd, previous.costUsd),
        },
        ...(event.model ? { model: event.model } : {}),
      };
    }
    case "invocation.completed": {
      const started = Date.parse(message.createdAt);
      return {
        ...message,
        durationMs:
          event.durationMs ?? (Number.isFinite(started) ? Date.now() - started : undefined),
        ...(event.model ? { model: event.model } : {}),
        progress: settleProgress(message.progress),
        state: "completed",
        retryable: false,
        activity: undefined,
      };
    }
    case "invocation.failed":
      return {
        ...message,
        content: event.error,
        progress: settleProgress(message.progress),
        state: "failed",
        retryable: true,
        activity: undefined,
      };
    case "invocation.canceled":
      return {
        ...message,
        progress: settleProgress(message.progress),
        state: "canceled",
        retryable: false,
        activity: undefined,
      };
    default:
      return message;
  }
}

export function turnEnded(message: GlobalAiMessage): boolean {
  return message.state === "completed" || message.state === "failed" || message.state === "canceled";
}
