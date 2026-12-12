import type { MistyActivityEntry } from "@/features/agents/conversations/state/activity";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import type { EngineOutput, Item } from "@/features/agents/turns/turn_item_types";

export type RunNoticeKind = "finished" | "failed" | "needs-you";

export type NoticeRun = Pick<
  MistyActivityEntry,
  | "run_id"
  | "state"
  | "conversation_id"
  | "agent_id"
  | "parent_run_id"
  | "delegation_depth"
  | "updated_at"
>;

export interface RunNotice {
  runId: string;
  kind: RunNoticeKind;
  conversationId: string;
  agentId: string;
}

type Hint = "asking" | "handoff";

const HANDOFF_STATUSES = new Set(["awaiting_answer", "awaiting_approval", "plan_proposed"]);
const ASKING_PHASES = new Set(["awaiting_approval", "awaiting_intervention", "awaiting_input"]);
const MOVED_ON = new Set(["response.delta", "user.steering"]);

const asksItem = (item: Item) =>
  item.type === "approval_request" ||
  item.type === "input_request" ||
  item.type === "proposed_plan";

const asking = (item: Item) =>
  item.type === "proposed_plan"
    ? !item.streaming && item.review.state === "waiting"
    : item.status === "waiting" || item.status === "pending";

function itemHint(output: EngineOutput): "asking" | "moved" | null {
  if (output.type === "turn_updated")
    return output.data.status === "waiting"
      ? "asking"
      : output.data.status === "running"
        ? "moved"
        : null;
  if (output.type === "item_delta")
    return output.data.field === "text" || output.data.field === "reasoning" ? "moved" : null;
  if (output.type !== "item_upserted") return null;
  const item = output.data;
  if (asksItem(item)) return asking(item) ? "asking" : "moved";
  return item.type === "assistant_message" || item.type === "reasoning" ? "moved" : null;
}
const STARTED = new Set(["invocation.started", "run.started", "tool.started"]);

function statusOf(result: unknown): string {
  let value = result;
  if (typeof value === "string") {
    try {
      value = JSON.parse(value) as unknown;
    } catch {
      return "";
    }
  }
  if (!value || typeof value !== "object") return "";
  const status = (value as { status?: unknown }).status;
  return typeof status === "string" ? status : "";
}

export function noticeKindOf(state: string, hint?: Hint): RunNoticeKind | null {
  if (state === "awaiting_approval" || state === "awaiting_intervention") return "needs-you";
  if (state === "failed") return "failed";
  if (state === "completed") return hint ? "needs-you" : "finished";
  if (state === "running" || state === "queued") return hint === "asking" ? "needs-you" : null;
  return null;
}

export class RunNoticeTracker {
  private readonly hints = new Map<string, Hint>();
  private readonly told = new Map<string, RunNoticeKind | null>();
  private seeded = false;

  constructor(private readonly since = Date.now()) {}

  noteEvent(runId: string, event: AiInvocationEvent): void {
    const loose = event as unknown as Record<string, unknown>;
    const kind = String(loose.type ?? "");
    const phase = typeof loose.phase === "string" ? loose.phase : "";
    const hint = event.type === "engine.items" ? itemHint(event.output) : null;
    if (
      hint === "asking" ||
      kind === "approval.required" ||
      (kind === "assistant.status" && ASKING_PHASES.has(phase))
    ) {
      this.hints.set(runId, "asking");
      return;
    }
    if (kind === "tool.completed" && HANDOFF_STATUSES.has(statusOf(loose.result))) {
      this.hints.set(runId, "handoff");
      return;
    }
    const started = STARTED.has(kind);
    const movedOn =
      hint === "moved" ||
      MOVED_ON.has(kind) ||
      (kind === "assistant.status" && phase !== "" && !phase.startsWith("awaiting"));
    if (started || (movedOn && this.hints.get(runId) === "asking")) {
      this.hints.delete(runId);
      if (this.told.get(runId) === "needs-you") this.told.set(runId, null);
    }
  }

  update(entries: readonly NoticeRun[]): RunNotice[] {
    const newest = new Map<string, NoticeRun>();
    for (const entry of entries) {
      if (entry.parent_run_id || entry.delegation_depth > 0 || !entry.conversation_id) continue;
      const known = newest.get(entry.conversation_id);
      if (!known || entry.updated_at > known.updated_at) newest.set(entry.conversation_id, entry);
    }
    const notices: RunNotice[] = [];
    for (const entry of newest.values()) {
      const kind = noticeKindOf(entry.state, this.hints.get(entry.run_id));
      const before = this.told.get(entry.run_id);
      this.told.set(entry.run_id, kind);
      if (!this.seeded || !kind || kind === before) continue;
      if (before === undefined && !(Date.parse(entry.updated_at) >= this.since)) continue;
      notices.push({
        runId: entry.run_id,
        kind,
        conversationId: entry.conversation_id,
        agentId: entry.agent_id ?? "",
      });
    }
    this.seeded = true;
    return notices;
  }
}

export function noticeTitle(agentName: string, kind: RunNoticeKind): string {
  const name = agentName.trim() || "Your agent";
  if (kind === "failed") return `${name} failed`;
  if (kind === "needs-you") return `${name} needs you`;
  return `${name} finished`;
}
