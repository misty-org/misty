import { create } from "zustand";
import { readRunFollow } from "@/features/agents/runs/invocations/invocation_subscription";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import type {
  AiInvocationEvent,
  EngineHelperKind,
  EngineHelperState,
  EnginePlanReview,
  EngineQuestion,
  EngineTodo,
} from "@/features/agents/runs/invocations/invocation_types";

export interface EngineAsk {
  requestId: string;
  questions: EngineQuestion[];
  settled: boolean;
}

export interface EngineHelperStep {
  id: string;
  name: string;
  state: "running" | "completed" | "failed";
  detail?: string;
}

export interface EngineHelper {
  id: string;
  kind: EngineHelperKind;
  title: string;
  state: EngineHelperState;
  summary?: string;
  steps: EngineHelperStep[];
  told: boolean;
}

export interface EngineTurn {
  thinking: string;
  answering: boolean;
  asks: EngineAsk[];
  todos: EngineTodo[];
  todosNote?: string;
  planDraft: string;
  plan?: EnginePlanReview;
  compacting: boolean;
  retry?: { attempt: number; max: number; message: string };
  model?: string;
  effort?: string;
  background: number;
  helpers: EngineHelper[];
  tools: Record<string, { name: string; goal: string }>;
  ended: boolean;
}

export const blankEngineTurn = (): EngineTurn => ({
  thinking: "",
  answering: false,
  asks: [],
  todos: [],
  planDraft: "",
  compacting: false,
  background: 0,
  helpers: [],
  tools: {},
  ended: false,
});

interface EngineTurnState {
  byRun: Record<string, EngineTurn>;
}

export const useEngineTurnStore = create<EngineTurnState>(() => ({ byRun: {} }));

const goalOf = (input: unknown) => {
  const value = (input ?? {}) as Record<string, unknown>;
  const text = [value.description, value.prompt, value.subagent_type].find(
    (field) => typeof field === "string" && field.trim(),
  );
  return typeof text === "string" ? text : "";
};

function mergeTodos(current: EngineTodo[], items: EngineTodo[], replace: boolean): EngineTodo[] {
  if (replace) return items;
  const next = [...current];
  for (const item of items) {
    const index = next.findIndex(
      (existing) => (item.id && existing.id === item.id) || existing.content === item.content,
    );
    if (index < 0) next.push(item);
    else next[index] = { ...next[index], ...item, status: item.status || next[index].status };
  }
  return next;
}

export function reduceEngineTurn(turn: EngineTurn, event: AiInvocationEvent): EngineTurn {
  switch (event.type) {
    case "thinking.delta":
      return { ...turn, thinking: turn.thinking + event.delta };
    case "response.delta":
      return turn.answering && !turn.retry ? turn : { ...turn, answering: true, retry: undefined };
    case "engine.question":
      return {
        ...turn,
        asks: [
          ...turn.asks.filter((ask) => ask.requestId !== event.requestId),
          { requestId: event.requestId, questions: event.questions, settled: false },
        ],
      };
    case "engine.question_settled":
      return {
        ...turn,
        asks: turn.asks.map((ask) =>
          ask.requestId === event.requestId ? { ...ask, settled: true } : ask,
        ),
      };
    case "engine.todos":
      return {
        ...turn,
        todos: mergeTodos(turn.todos, event.items ?? [], event.replace),
        todosNote: event.replace ? event.explanation || undefined : turn.todosNote,
      };
    case "helper.started":
    case "helper.updated":
    case "helper.ended": {
      const existing = turn.helpers.find((helper) => helper.id === event.helperId);
      const next: EngineHelper = {
        id: event.helperId,
        kind: event.kind ?? existing?.kind ?? "agent",
        title: event.title?.trim() || existing?.title || turn.tools[event.helperId]?.goal || "",
        state:
          existing && endedState(existing.state) && event.type !== "helper.ended"
            ? existing.state
            : event.state,
        summary: event.summary || existing?.summary,
        steps: existing?.steps ?? [],
        told: true,
      };
      return { ...turn, helpers: upsertHelper(turn.helpers, next) };
    }
    case "engine.plan_draft":
      return { ...turn, planDraft: event.replace ? event.text : turn.planDraft + event.text };
    case "engine.plan_review":
      return { ...turn, plan: event.review, planDraft: "" };
    case "engine.plan_settled":
      return turn.plan?.planId === event.planId
        ? { ...turn, plan: { ...turn.plan, status: event.status } }
        : turn;
    case "engine.compaction":
      return { ...turn, compacting: event.active };
    case "engine.retry":
      return { ...turn, retry: { attempt: event.attempt, max: event.max, message: event.message } };
    case "engine.model":
      return {
        ...turn,
        model: event.model ?? turn.model,
        effort: event.effort ?? turn.effort,
      };
    case "engine.background":
      return { ...turn, background: event.pending };
    case "tool.started": {
      if (!event.parentToolCallId)
        return {
          ...turn,
          tools: { ...turn.tools, [event.toolCallId]: { name: event.toolName, goal: "" } },
        };
      const parent = event.parentToolCallId;
      const step: EngineHelperStep = {
        id: event.toolCallId,
        name: event.toolName,
        state: "running",
      };
      const existing = turn.helpers.find((helper) => helper.id === parent);
      if (existing?.steps.some((item) => item.id === step.id)) return turn;
      const helper: EngineHelper = existing
        ? { ...existing, steps: [...existing.steps, step] }
        : {
            id: parent,
            kind: "agent",
            title: turn.tools[parent]?.goal ?? "",
            state: "working",
            steps: [step],
            told: false,
          };
      return { ...turn, helpers: upsertHelper(turn.helpers, helper) };
    }
    case "tool.detail": {
      const detail = event.activity.detail;
      const task = turn.tools[event.toolCallId];
      const tools =
        task && !task.goal && event.activity.input !== undefined
          ? { ...turn.tools, [event.toolCallId]: { ...task, goal: goalOf(event.activity.input) } }
          : turn.tools;
      return {
        ...turn,
        tools,
        helpers: turn.helpers.map((helper) => ({
          ...helper,
          title:
            helper.id === event.toolCallId && !helper.title
              ? goalOf(event.activity.input)
              : helper.title,
          steps: helper.steps.map((step) =>
            step.id === event.toolCallId && detail ? { ...step, detail } : step,
          ),
        })),
      };
    }
    case "tool.completed":
    case "tool.failed": {
      const state = event.type === "tool.failed" ? "failed" : "completed";
      return {
        ...turn,
        helpers: turn.helpers.map((helper) =>
          helper.id === event.toolCallId
            ? helper.told
              ? helper
              : { ...helper, state: state === "failed" ? "failed" : "done" }
            : {
                ...helper,
                steps: helper.steps.map((step) =>
                  step.id === event.toolCallId ? { ...step, state } : step,
                ),
              },
        ),
      };
    }
    case "invocation.completed":
    case "invocation.failed":
    case "invocation.canceled":
      return {
        ...turn,
        ended: true,
        compacting: false,
        retry: undefined,
        asks: turn.asks.map((ask) => ({ ...ask, settled: true })),
        helpers: turn.helpers.map((helper) =>
          endedState(helper.state)
            ? helper
            : {
                ...helper,
                state:
                  event.type === "invocation.completed"
                    ? "done"
                    : event.type === "invocation.canceled"
                      ? "stopped"
                      : "failed",
                steps: helper.steps.map((step) =>
                  step.state === "running" ? { ...step, state: "failed" } : step,
                ),
              },
        ),
      };
    default:
      return turn;
  }
}

export function endedState(state: EngineHelperState) {
  return state === "done" || state === "failed" || state === "stopped";
}

function upsertHelper(helpers: EngineHelper[], next: EngineHelper) {
  return helpers.some((helper) => helper.id === next.id)
    ? helpers.map((helper) => (helper.id === next.id ? next : helper))
    : [...helpers, next];
}

export const engineEvent = (type: string) =>
  type === "thinking.delta" ||
  type.startsWith("engine.") ||
  type.startsWith("helper.") ||
  type.startsWith("tool.") ||
  type === "response.delta" ||
  type.startsWith("invocation.");

function apply(runId: string, event: AiInvocationEvent) {
  if (!engineEvent(event.type)) return;
  useEngineTurnStore.setState((state) => {
    const current = state.byRun[runId];
    if (!current && (event.type === "response.delta" || event.type.startsWith("invocation.")))
      return state;
    return { byRun: { ...state.byRun, [runId]: reduceEngineTurn(current ?? blankEngineTurn(), event) } };
  });
}

let watching = false;

export function watchEngineTurns() {
  if (watching) return;
  watching = true;
  try {
    watchAllRunEvents(apply);
  } catch {
    watching = false;
  }
}

const restored = new Set<string>();

export async function restoreEngineTurn(runId: string) {
  if (restored.has(runId) || useEngineTurnStore.getState().byRun[runId]) return;
  restored.add(runId);
  const follow = await readRunFollow(runId).catch(() => undefined);
  if (
    !follow?.events.some(
      (event) =>
        event.type === "thinking.delta" ||
        event.type.startsWith("engine.") ||
        event.type.startsWith("helper."),
    )
  )
    return;
  const turn = follow.events.reduce(reduceEngineTurn, blankEngineTurn());
  useEngineTurnStore.setState((state) =>
    state.byRun[runId] ? state : { byRun: { ...state.byRun, [runId]: turn } },
  );
}

export function seedEngineTurn(runId: string, turn: EngineTurn | undefined) {
  if (!turn) return;
  restored.add(runId);
  useEngineTurnStore.setState((state) =>
    state.byRun[runId] === turn ? state : { byRun: { ...state.byRun, [runId]: turn } },
  );
}
