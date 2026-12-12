import type {
  AiProgressItem,
  EngineTodo,
} from "@/features/agents/runs/invocations/invocation_types";
import type { StoredEngineV1 } from "@/features/agents/channel-threads/thread_types";
import { byteSize, shrinkToFit } from "@/features/agents/channel-threads/thread_body";
import { stepTarget } from "@/features/agents/progress/progress_timeline";
import type {
  DeltaField,
  EngineOutput,
  Item,
  ItemDelta,
  ItemOf,
  ItemStatus,
  LimitWindow,
  TokenUsage,
  TurnRecord,
} from "./turn_item_types";

export interface TurnItems {
  order: string[];
  items: Record<string, Item>;
  live: Record<string, Partial<Record<DeltaField, string>>>;
  turn?: TurnRecord;
  usage?: TokenUsage;
  limits?: LimitWindow[];
  background?: number;
  session?: { model?: string | null; effort?: string | null };
  ended?: boolean;
}

export const emptyTurnItems = (): TurnItems => ({ order: [], items: {}, live: {} });

const stepTypes = new Set<Item["type"]>([
  "command",
  "tool",
  "file_change",
  "file_read",
  "search",
  "subagent",
]);

export const isStep = (item: Item) => stepTypes.has(item.type);

export const terminalStatus = (status: ItemStatus) =>
  status === "completed" ||
  status === "failed" ||
  status === "cancelled" ||
  status === "interrupted";

export function upsertItem(state: TurnItems, item: Item): TurnItems {
  const known = item.id in state.items;
  const live = { ...state.live };
  delete live[item.id];
  return {
    ...state,
    order: known ? state.order : [...state.order, item.id],
    items: { ...state.items, [item.id]: item },
    live,
  };
}

export function applyDelta(state: TurnItems, delta: ItemDelta): TurnItems {
  if (!delta.chunk) return state;
  const current = state.live[delta.itemId] ?? {};
  return {
    ...state,
    live: {
      ...state.live,
      [delta.itemId]: { ...current, [delta.field]: `${current[delta.field] ?? ""}${delta.chunk}` },
    },
  };
}

export function applyOutput(state: TurnItems, output: EngineOutput): TurnItems {
  switch (output.type) {
    case "item_upserted":
      return upsertItem(state, output.data);
    case "item_delta":
      return applyDelta(state, output.data);
    case "turn_updated":
      return {
        ...state,
        turn: output.data,
        usage: output.data.usage ?? state.usage,
        ended: state.ended && !terminalTurn(output.data.status) ? false : state.ended,
      };
    case "usage_updated":
      return { ...state, usage: output.data };
    case "limits_updated":
      return { ...state, limits: output.data };
    case "background_work":
      return { ...state, background: output.data.pending };
    case "session_updated": {
      const model = typeof output.data.model === "string" ? output.data.model : undefined;
      const effort = typeof output.data.effort === "string" ? output.data.effort : undefined;
      if (!model && !effort) return state;
      return {
        ...state,
        session: {
          model: model ?? state.session?.model,
          effort: effort ?? state.session?.effort,
        },
      };
    }
    case "terminal":
      return { ...state, ended: true };
    default:
      return state;
  }
}

const terminalTurn = (status: TurnRecord["status"]) =>
  status === "completed" ||
  status === "interrupted" ||
  status === "cancelled" ||
  status === "failed";

export function applyBatch(
  state: TurnItems,
  upserts: readonly Item[],
  deltas: readonly ItemDelta[],
): TurnItems {
  let next = state;
  for (const item of upserts) next = upsertItem(next, item);
  for (const delta of deltas) next = applyDelta(next, delta);
  return next;
}

export function seedItems(items: readonly Item[]): TurnItems {
  return applyBatch(emptyTurnItems(), items, []);
}

function withLive(item: Item, live: Partial<Record<DeltaField, string>> | undefined): Item {
  if (!live) return item;
  switch (item.type) {
    case "assistant_message":
      return live.text ? { ...item, text: `${item.text}${live.text}` } : item;
    case "reasoning":
      return live.reasoning ? { ...item, text: `${item.text}${live.reasoning}` } : item;
    case "command":
      return live.output ? { ...item, output: `${item.output ?? ""}${live.output}` } : item;
    case "proposed_plan":
      return live.plan_markdown
        ? { ...item, markdown: `${item.markdown}${live.plan_markdown}` }
        : item;
    default:
      return item;
  }
}

export function itemList(state: TurnItems | undefined): Item[] {
  if (!state) return [];
  return state.order.flatMap((id) => {
    const item = state.items[id];
    return item ? [withLive(item, state.live[id])] : [];
  });
}

export function coalesceOutputs(outputs: readonly EngineOutput[]): {
  upserts: Item[];
  deltas: ItemDelta[];
} {
  const latest = new Map<string, Item>();
  const pending = new Map<string, ItemDelta[]>();
  for (const output of outputs) {
    if (output.type === "item_upserted") {
      latest.delete(output.data.id);
      latest.set(output.data.id, output.data);
      pending.delete(output.data.id);
    } else if (output.type === "item_delta" && output.data.chunk) {
      const list = pending.get(output.data.itemId) ?? [];
      const last = list[list.length - 1];
      if (last && last.field === output.data.field)
        list[list.length - 1] = { ...last, chunk: `${last.chunk}${output.data.chunk}` };
      else list.push({ ...output.data });
      pending.set(output.data.itemId, list);
    }
  }
  return { upserts: [...latest.values()], deltas: [...pending.values()].flat() };
}

const outputSteps = [32_000, 8_000, 2_000, 500, 120];

export const keepTail = (text: string, most: number) =>
  text.length > most ? text.slice(text.length - most) : text;

function tailOutput(item: Item, most: number): Item {
  if (item.type === "command" && typeof item.output === "string" && item.output.length > most)
    return { ...item, output: keepTail(item.output, most), outputTruncated: true };
  if (item.type === "tool" && typeof item.output === "string" && item.output.length > most)
    return { ...item, output: keepTail(item.output, most) };
  return item;
}

export function fitItem(item: Item, budget: number): Item | null {
  if (byteSize(item) <= budget) return item;
  let tailed = item;
  for (const most of outputSteps) {
    tailed = tailOutput(item, most);
    if (byteSize(tailed) <= budget) return tailed;
  }
  return shrinkToFit(tailed, budget);
}

export function fitDelta(delta: ItemDelta, budget: number): ItemDelta | null {
  if (byteSize(delta) <= budget) return delta;
  if (delta.field === "output")
    for (const most of outputSteps) {
      const tailed = { ...delta, chunk: keepTail(delta.chunk, most) };
      if (byteSize(tailed) <= budget) return tailed;
    }
  return shrinkToFit(delta, budget);
}

const textOf = (value: unknown): string | undefined => {
  if (typeof value === "string") return value;
  if (value && typeof value === "object") {
    const content = (value as { content?: unknown }).content;
    if (typeof content === "string") return content;
  }
  return undefined;
};

const failedOutput = (value: unknown) =>
  Boolean(value && typeof value === "object" && (value as { isError?: unknown }).isError);

function progressState(status: ItemStatus): "running" | "completed" | "failed" {
  if (status === "completed") return "completed";
  if (status === "failed" || status === "cancelled" || status === "interrupted") return "failed";
  return "running";
}

const stepNames: Partial<Record<Item["type"], string>> = {
  command: "Bash",
  file_change: "apply_patch",
  file_read: "Read",
  search: "web_search",
};

export function stepToProgress(item: Item): Extract<AiProgressItem, { type: "tool" }> | null {
  const base = {
    type: "tool" as const,
    id: item.native?.id ?? item.id,
    state: progressState(item.status),
    startedAt: item.startedAtMs ?? undefined,
    durationMs:
      item.startedAtMs && item.completedAtMs ? item.completedAtMs - item.startedAtMs : undefined,
  };
  switch (item.type) {
    case "command": {
      const failed = base.state === "failed";
      return {
        ...base,
        name: "Bash",
        args: { command: item.command, ...(item.title ? { description: item.title } : {}) },
        result: failed
          ? { isError: true, content: item.output ?? "" }
          : { stdout: item.output ?? "", stderr: "", interrupted: false },
        error: failed ? item.output || undefined : undefined,
        activity: item.output ? { output: item.output } : undefined,
      };
    }
    case "tool": {
      const failed = base.state === "failed";
      const error = failed ? (textOf(item.output) ?? "") : undefined;
      return {
        ...base,
        name: item.name,
        args: item.input,
        result: item.output ?? undefined,
        error: failed && error ? error : undefined,
        pictures: item.pictures.length ? item.pictures : undefined,
      };
    }
    case "file_change": {
      const first = item.changes[0];
      return {
        ...base,
        name: stepNames.file_change!,
        path: item.path,
        args: {
          path: item.path,
          kind: first?.kind,
          diff: first?.diff ?? item.diff ?? undefined,
          changes: item.changes,
        },
        result: { status: base.state === "failed" ? "failed" : "completed" },
      };
    }
    case "file_read":
      return {
        ...base,
        name: stepNames.file_read!,
        path: item.path,
        args: { file_path: item.path },
      };
    case "search":
      return {
        ...base,
        name: item.kind === "web" ? "web_search" : "Grep",
        args: { query: item.queries.join(" ") },
        result: { results: item.results },
      };
    case "subagent":
      return {
        ...base,
        name: "Agent",
        args: { description: item.title ?? item.prompt, prompt: item.prompt },
        result: item.result ?? undefined,
      };
    default:
      return null;
  }
}

export interface TurnSegment {
  key: string;
  kind: "text" | "steps" | "said";
  text?: string;
  steps?: Extract<AiProgressItem, { type: "tool" }>[];
}

export function turnSegments(items: readonly Item[]): TurnSegment[] {
  const segments: TurnSegment[] = [];
  const helpers = new Set(
    items.flatMap((item) => (item.type === "subagent" ? [item.native?.id ?? item.subagentId] : [])),
  );
  for (const item of items) {
    if (item.parentId || item.type === "subagent") continue;
    if (item.type === "user_message") {
      if (item.intent === "steer" || item.intent === "promoted_queued_to_steer")
        segments.push({ key: item.id, kind: "said", text: item.text.trim() });
      continue;
    }
    if (item.type === "tool" && item.native && helpers.has(item.native.id)) continue;
    if (item.type === "assistant_message") {
      const text = item.text.trim();
      if (!text) continue;
      const last = segments[segments.length - 1];
      if (last?.kind === "text") last.text = `${last.text}\n\n${text}`;
      else segments.push({ key: item.id, kind: "text", text });
      continue;
    }
    if (!isStep(item)) continue;
    const step = stepToProgress(item);
    if (!step) continue;
    const last = segments[segments.length - 1];
    if (last?.kind === "steps") last.steps!.push(step);
    else segments.push({ key: item.id, kind: "steps", steps: [step] });
  }
  return segments;
}

export function itemsToProgress(items: readonly Item[]): AiProgressItem[] {
  return turnSegments(items).flatMap((segment): AiProgressItem[] =>
    segment.kind === "steps"
      ? (segment.steps ?? [])
      : segment.kind === "text"
        ? [{ type: "note", text: segment.text ?? "" }]
        : [],
  );
}

export function reasoningOf(items: readonly Item[]): string {
  return items
    .filter((item): item is ItemOf<"reasoning"> => item.type === "reasoning" && !item.parentId)
    .map((item) => item.text.trim())
    .filter(Boolean)
    .join("\n\n");
}

export function answerOf(items: readonly Item[]): string {
  return items
    .filter(
      (item): item is ItemOf<"assistant_message"> =>
        item.type === "assistant_message" && !item.parentId,
    )
    .map((item) => item.text.trim())
    .filter(Boolean)
    .join("\n\n");
}

const todoStatus: Record<string, NonNullable<EngineTodo["status"]>> = {
  pending: "pending",
  running: "active",
  waiting: "active",
  completed: "complete",
  failed: "blocked",
};

export function todosOf(items: readonly Item[]): { todos: EngineTodo[]; note?: string } {
  const list = [...items]
    .reverse()
    .find((item): item is ItemOf<"todo_list"> => item.type === "todo_list");
  if (!list) return { todos: [] };
  return {
    todos: list.steps.map((step) => ({
      id: step.id,
      content: step.text,
      status: todoStatus[step.status] ?? "pending",
    })),
    note: list.explanation ?? undefined,
  };
}

export type TurnHelperState = "working" | "waiting" | "done" | "failed" | "stopped";

export interface TurnHelperStep {
  id: string;
  name: string;
  state: "running" | "completed" | "failed";
  detail?: string;
}

export interface TurnHelper {
  id: string;
  kind: "agent" | "task";
  title: string;
  state: TurnHelperState;
  summary?: string;
  steps: TurnHelperStep[];
  told: boolean;
}

export const helperEnded = (state: TurnHelperState) =>
  state === "done" || state === "failed" || state === "stopped";

const helperState = (status: ItemStatus): TurnHelperState =>
  status === "completed"
    ? "done"
    : status === "failed"
      ? "failed"
      : status === "cancelled" || status === "interrupted"
        ? "stopped"
        : status === "waiting"
          ? "waiting"
          : "working";

export function helpersOf(items: readonly Item[]): TurnHelper[] {
  return items
    .filter((item): item is ItemOf<"subagent"> => item.type === "subagent")
    .map((helper) => ({
      id: helper.native?.id ?? helper.subagentId,
      kind: "agent" as const,
      title: helper.title || helper.prompt.split("\n")[0] || "Sub-agent",
      state: helperState(helper.status),
      summary: helper.result ?? helper.progress ?? undefined,
      told: terminalStatus(helper.status),
      steps: items
        .filter((child) => child.parentId === helper.id && isStep(child))
        .flatMap((child) => {
          const step = stepToProgress(child);
          const detail = step ? stepTarget(step) : "";
          return step
            ? [{ id: step.id, name: step.name, state: step.state, ...(detail ? { detail } : {}) }]
            : [];
        }),
    }));
}

export function waitingApprovals(items: readonly Item[]): ItemOf<"approval_request">[] {
  return items.filter(
    (item): item is ItemOf<"approval_request"> =>
      item.type === "approval_request" && !terminalStatus(item.status),
  );
}

export interface ChangedFile {
  path: string;
  added?: number;
  removed?: number;
}

const editTools = new Set(["Edit", "Write", "MultiEdit", "NotebookEdit"]);

export function changedFiles(
  items: readonly Item[],
  lines: (args: unknown) => { additions: number; deletions: number } | null,
): ChangedFile[] {
  const byPath = new Map<string, ChangedFile>();
  const add = (path: string, added = 0, removed = 0) => {
    const known = byPath.get(path);
    byPath.set(path, {
      path,
      added: (known?.added ?? 0) + added,
      removed: (known?.removed ?? 0) + removed,
    });
  };
  for (const item of items) {
    if (item.status !== "completed") continue;
    if (item.type === "file_change") {
      for (const change of item.changes.length ? item.changes : [{ path: item.path }])
        add(change.path, item.additions ?? 0, item.deletions ?? 0);
    } else if (item.type === "tool" && editTools.has(item.name)) {
      const input = item.input as { file_path?: unknown; notebook_path?: unknown } | null;
      const path = input?.file_path ?? input?.notebook_path;
      if (typeof path !== "string" || !path) continue;
      const counted = lines(item.input);
      add(path, counted?.additions ?? 0, counted?.deletions ?? 0);
    }
  }
  return [...byPath.values()];
}

const v1Status = (state: "running" | "completed" | "failed", done: boolean): ItemStatus =>
  state === "completed" ? "completed" : state === "failed" ? "failed" : done ? "failed" : "running";

export function itemsFromV1(input: {
  turnId: string;
  threadId: string;
  content: string;
  reasoning?: string;
  progress?: AiProgressItem[];
  engine?: StoredEngineV1;
  done: boolean;
}): Item[] {
  const items: Item[] = [];
  const base = (kind: string, ordinal: number, status: ItemStatus) => ({
    id: `item:${input.turnId}:${kind}:#${ordinal}`,
    threadId: input.threadId,
    turnId: input.turnId,
    ordinal,
    status,
  });
  const push = (make: (ordinal: number) => Item) => items.push(make(items.length));
  const thinking = input.engine?.thinking?.trim() || input.reasoning?.trim();
  if (thinking)
    push((ordinal) => ({
      ...base("reasoning", ordinal, "completed"),
      type: "reasoning",
      text: thinking,
      streaming: false,
    }));
  let lastNote = "";
  for (const step of input.progress ?? []) {
    if (step.type === "note") {
      const text = step.text.trim();
      if (!text) continue;
      lastNote = text;
      push((ordinal) => ({
        ...base("assistant_message", ordinal, "completed"),
        type: "assistant_message",
        text,
        streaming: false,
      }));
      continue;
    }
    const failed = step.state === "failed";
    const output =
      step.result !== undefined
        ? step.result
        : failed
          ? { isError: true, content: step.error ?? step.activity?.output ?? "" }
          : (step.activity?.output ?? undefined);
    push((ordinal) => ({
      ...base("tool", ordinal, v1Status(step.state, input.done)),
      native: step.id ? { strength: "weak", id: step.id } : undefined,
      startedAtMs: step.startedAt,
      completedAtMs:
        step.startedAt && step.durationMs ? step.startedAt + step.durationMs : undefined,
      type: "tool",
      name: step.name,
      input: step.args ?? null,
      output:
        failed && step.error && !failedOutput(output)
          ? { isError: true, content: step.error }
          : output,
      pictures: step.pictures ?? [],
    }));
  }
  const answer = input.content.trim();
  if (answer && answer !== lastNote && !answer.startsWith(`${lastNote}\n\nStill incomplete:`))
    push((ordinal) => ({
      ...base("assistant_message", ordinal, "completed"),
      type: "assistant_message",
      text: answer,
      streaming: false,
    }));
  const todos = input.engine?.todos ?? [];
  if (todos.length)
    push((ordinal) => ({
      ...base("todo_list", ordinal, "completed"),
      type: "todo_list",
      explanation: input.engine?.todosNote ?? null,
      steps: todos.map((todo, index) => ({
        id: todo.id ?? String(index),
        text: todo.content,
        status:
          todo.status === "complete"
            ? "completed"
            : todo.status === "active"
              ? "running"
              : todo.status === "blocked"
                ? "failed"
                : "pending",
        depth: 0,
      })),
    }));
  return items;
}
