import type { AiProgressItem, EngineTodo } from "../runs/invocationTypes";
import { plainLine, stepView } from "../progress/stepView";
import { editsFiles, pathOf, toolKind, type ToolKind } from "../progress/toolWords";
import { contentText } from "../progress/toolResult";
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
} from "./turnItemTypes";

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

const textOf = (value: unknown): string | undefined => {
  if (typeof value === "string") return value;
  if (value && typeof value === "object")
    return contentText(value) ?? contentText((value as { content?: unknown }).content);
  return undefined;
};

function progressState(status: ItemStatus): "running" | "completed" | "failed" {
  if (status === "completed") return "completed";
  if (status === "failed" || status === "cancelled" || status === "interrupted") return "failed";
  return "running";
}

/** A step nobody let run is no failure, and neither is one that was stopped. */
const stoppedAs = (status: ItemStatus): "skipped" | "stopped" | undefined =>
  status === "cancelled" ? "skipped" : status === "interrupted" ? "stopped" : undefined;

/** A tool by its server too, which its words are made from. */
const wholeToolName = ({ name, server }: ItemOf<"tool">) =>
  server && !name.startsWith("mcp__") ? `mcp__${server}__${name}` : name;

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
    stopped: stoppedAs(item.status),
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
        name: wholeToolName(item),
        title: item.title ?? undefined,
        path: ["read", "edit"].includes(toolKind(item.name)) ? pathOf(item.input) : undefined,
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
        args: { query: item.queries.join(", ") },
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

const cards = [
  "compaction",
  "checkpoint",
  "notice",
  "html_render",
  "secret_card",
  "citation",
  "handoff",
] as const;

export type CardItem = ItemOf<(typeof cards)[number]>;

const isCard = (item: Item): item is CardItem =>
  (cards as readonly Item["type"][]).includes(item.type);

export interface TurnSegment {
  key: string;
  kind: "text" | "steps" | "said" | "thought" | "card";
  text?: string;
  /** What the agent thought here, or before and between these steps. */
  thinking?: { text: string; over: boolean };
  card?: CardItem;
  steps?: Extract<AiProgressItem, { type: "tool" }>[];
}

export function turnSegments(items: readonly Item[]): TurnSegment[] {
  const segments: TurnSegment[] = [];
  const helpers = new Set(
    items.flatMap((item) => (item.type === "subagent" ? [item.native?.id ?? item.subagentId] : [])),
  );
  for (const [index, item] of items.entries()) {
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
    if (item.type === "reasoning") {
      const text = item.text.trim();
      if (!text) continue;
      const over = !item.streaming || terminalStatus(item.status) || index < items.length - 1;
      const last = segments[segments.length - 1];
      if (last?.kind === "steps" || last?.kind === "thought")
        last.thinking = {
          text: last.thinking ? `${last.thinking.text}\n\n${text}` : text,
          over,
        };
      else segments.push({ key: item.id, kind: "thought", thinking: { text, over } });
      continue;
    }
    if (isCard(item)) {
      segments.push({ key: item.id, kind: "card", card: item });
      continue;
    }
    if (!isStep(item)) continue;
    const step = stepToProgress(item);
    if (!step) continue;
    const last = segments[segments.length - 1];
    if (last?.kind === "steps") last.steps!.push(step);
    else if (last?.kind === "thought") Object.assign(last, { kind: "steps", steps: [step] });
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
  kind: ToolKind;
  /** What it did, such as "Read", or the engine's own words for the whole step. */
  name: string;
  state: "running" | "completed" | "failed";
  detail?: string;
  /** What it said or thought, which is no step. */
  said?: boolean;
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
        : status === "waiting" || status === "pending"
          ? "waiting"
          : "working";

export function helpersOf(items: readonly Item[]): TurnHelper[] {
  // Older turns kept a long command a second time, as a helper.
  const commands = new Set(
    items.flatMap((item) => (item.type === "command" && item.native ? [item.native.id] : [])),
  );
  return items
    .filter((item): item is ItemOf<"subagent"> => item.type === "subagent")
    .filter((item) => !commands.has(item.native?.id ?? item.subagentId))
    .map((helper) => ({
      id: helper.native?.id ?? helper.subagentId,
      kind: "agent" as const,
      title: helper.title || helper.prompt.split("\n")[0] || "Sub-agent",
      state: helperState(helper.status),
      summary: helper.result ?? helper.progress ?? undefined,
      told: terminalStatus(helper.status),
      steps: items
        .filter((child) => child.parentId === helper.id)
        .flatMap((child) => helperStep(child, helper.result)),
    }));
}

function helperStep(child: Item, result: string | null | undefined): TurnHelperStep[] {
  if (child.type === "assistant_message" || child.type === "reasoning") {
    const text = child.text.trim();
    // Its last words are its result, which has a place of its own.
    if (!text || text === result?.trim()) return [];
    return [
      {
        id: child.id,
        kind: "thought",
        name: child.type === "reasoning" ? "Thought" : "Said",
        state: terminalStatus(child.status) || !child.streaming ? "completed" : "running",
        detail: plainLine(text),
        said: true,
      },
    ];
  }
  if (!isStep(child)) return [];
  const step = stepToProgress(child);
  if (!step) return [];
  const { kind, verb, said, target } = stepView({ ...step, attempts: 1 });
  const detail = said ? "" : target;
  return [
    {
      id: step.id,
      kind,
      name: said || verb,
      state: step.stopped ? "completed" : step.state,
      ...(detail ? { detail } : {}),
    },
  ];
}

/** How many steps a helper took, without what it said between them. */
export const stepCount = ({ steps }: TurnHelper) => steps.filter((step) => !step.said).length;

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
      if (item.changes.length < 2)
        add(item.changes[0]?.path ?? item.path, item.additions ?? 0, item.deletions ?? 0);
      else
        for (const { path, diff } of item.changes) {
          const counted = diff ? lines({ diff }) : null;
          add(path, counted?.additions ?? 0, counted?.deletions ?? 0);
        }
    } else if (item.type === "tool" && !item.server && editsFiles(item.name)) {
      const path = pathOf(item.input);
      if (!path) continue;
      const counted = lines(item.input);
      add(path, counted?.additions ?? 0, counted?.deletions ?? 0);
    }
  }
  return [...byPath.values()];
}
