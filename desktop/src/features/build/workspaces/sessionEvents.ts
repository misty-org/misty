import {
  itemEvent,
  itemWaits,
  recordedSteps,
  recordsItem,
  usageEvent,
} from "@misty/agent-kit/turns/recordedItems";
import { terminalStatus } from "@misty/agent-kit/turns/turnItems";
import type { Item } from "@misty/agent-kit/turns/turnItemTypes";
import type { AiInvocationEvent, EngineOutput } from "@features/agents/transcript";
import { useSessionRegistry, type UnifiedSessionStatus } from "@features/agents/sessions";
import {
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
} from "./workspaceStructuredSessionStore";

/** Shows a conversation's state in the sidebar. */
export function syncRegistryStatus(
  registrySessionId: string | undefined,
  status: UnifiedSessionStatus,
  detail?: string,
) {
  if (!registrySessionId) return;
  const reg = useSessionRegistry.getState();
  if (typeof reg?.updateStatus === "function") {
    reg.updateStatus(registrySessionId, status, detail);
  }
}

const waitingFor = (item: Item) =>
  item.type === "input_request" ? (item.questions[0]?.question ?? "") : "Review its plan";

/** Something asked of Buddy on screen. Its tools read other apps, and what they saw is never saved with the chat or
 * synced. */
const askedOnScreen = (runId: string) => runId.startsWith("buddy-");

const withoutScreen = (item: Item): Item =>
  item.type === "tool" ? { ...item, output: null, pictures: [] } : item;

type PendingTextDelta = {
  conversationId: string;
  runId: string;
  kind: "text_delta" | "reasoning_delta";
  itemId?: string;
  delta: string;
};

const pendingStreamDeltas = new Map<string, PendingTextDelta[]>();
let streamDeltaFrame = 0;

function flushStreamDeltas(onlyRunId?: string) {
  const store = useWorkspaceStructuredSessionStore.getState();
  if (onlyRunId !== undefined) {
    const queued = pendingStreamDeltas.get(onlyRunId);
    if (!queued?.length) return;
    pendingStreamDeltas.delete(onlyRunId);
    for (const item of queued) {
      store.appendEvent(
        item.conversationId,
        item.runId,
        item.kind,
        item.kind === "reasoning_delta"
          ? { item_id: item.itemId, delta: item.delta }
          : { delta: item.delta },
        { status: "running" },
      );
    }
    return;
  }
  streamDeltaFrame = 0;
  if (pendingStreamDeltas.size === 0) return;
  const entries = [...pendingStreamDeltas.entries()];
  pendingStreamDeltas.clear();
  for (const [, queued] of entries) {
    for (const item of queued) {
      store.appendEvent(
        item.conversationId,
        item.runId,
        item.kind,
        item.kind === "reasoning_delta"
          ? { item_id: item.itemId, delta: item.delta }
          : { delta: item.delta },
        { status: "running" },
      );
    }
  }
}

function queueStreamDelta(entry: PendingTextDelta) {
  if (typeof requestAnimationFrame !== "function") {
    useWorkspaceStructuredSessionStore
      .getState()
      .appendEvent(
        entry.conversationId,
        entry.runId,
        entry.kind,
        entry.kind === "reasoning_delta"
          ? { item_id: entry.itemId, delta: entry.delta }
          : { delta: entry.delta },
        { status: "running" },
      );
    return;
  }
  let list = pendingStreamDeltas.get(entry.runId);
  if (!list) {
    list = [];
    pendingStreamDeltas.set(entry.runId, list);
  }
  const last = list[list.length - 1];
  if (
    last &&
    last.conversationId === entry.conversationId &&
    last.kind === entry.kind &&
    last.itemId === entry.itemId
  ) {
    last.delta += entry.delta;
  } else {
    list.push({ ...entry });
  }
  if (!streamDeltaFrame) streamDeltaFrame = requestAnimationFrame(() => flushStreamDeltas());
}

/** How much of one thought its run already holds. */
const thoughtLength = (conversationId: string, runId: string, itemId: string) => {
  flushStreamDeltas(runId);
  return (
    useWorkspaceStructuredSessionStore
      .getState()
      .sessions[conversationId]?.runs.find((entry) => entry.run.id === runId)?.events ?? []
  ).reduce(
    (length, { kind, payload }) =>
      kind === "reasoning_delta" && payload.item_id === itemId
        ? length + String(payload.delta ?? "").length
        : length,
    0,
  );
};

/** The thoughts helpers are still having. They are kept whole with their helper, never with the turn's own. */
const helperThoughts = new Set<string>();

/** The words of each message in the reply, by run. An agent can take one back. */
const drafts = new Map<string, Map<string, string>>();

/** Removes a message the agent started over in another one. */
function takeBack(conversationId: string, runId: string, itemId: string) {
  const draft = drafts.get(runId)?.get(itemId);
  drafts.get(runId)?.delete(itemId);
  const store = useWorkspaceStructuredSessionStore.getState();
  const turn = store.sessions[conversationId]?.runs.find((entry) => entry.run.id === runId);
  if (!draft || !turn) return;
  const said = (payload: Record<string, unknown>) => String(payload.delta ?? "");
  const whole = turn.events
    .map(({ kind, payload }) => (kind === "text_delta" ? said(payload) : ""))
    .join("");
  const from = whole.lastIndexOf(draft);
  if (from < 0) return;
  const to = from + draft.length;
  let at = 0;
  const events = turn.events.map((event) => {
    if (event.kind !== "text_delta") return event;
    const text = said(event.payload);
    const start = at;
    at += text.length;
    if (start >= to || at <= from) return event;
    const delta = text.slice(0, Math.max(0, from - start)) + text.slice(Math.max(0, to - start));
    return { ...event, payload: { ...event.payload, delta } };
  });
  store.showSaved(conversationId, [{ ...turn, events }], { newer: true, live: true });
}

/** Keeps what a message says so far, in case the agent takes it back. */
function noteDraft(runId: string, itemId: string, change: (before: string) => string) {
  const ofRun = drafts.get(runId) ?? new Map<string, string>();
  ofRun.set(itemId, change(ofRun.get(itemId) ?? ""));
  drafts.set(runId, ofRun);
}

function handleEngineOutput(
  conversationId: string,
  runId: string,
  output: EngineOutput,
  viewerUserId: string,
  registrySessionId?: string,
) {
  const store = useWorkspaceStructuredSessionStore.getState();
  if (output.type === "item_delta") {
    const { field, itemId, chunk } = output.data;
    if (field === "text") noteDraft(runId, itemId, (before) => before + chunk);
    if (
      output.data.field === "reasoning" &&
      output.data.chunk &&
      !helperThoughts.has(output.data.itemId)
    ) {
      queueStreamDelta({
        conversationId,
        runId,
        kind: "reasoning_delta",
        itemId: output.data.itemId,
        delta: output.data.chunk,
      });
    }
    return;
  }
  flushStreamDeltas(runId);
  if (output.type === "item_upserted") {
    const item = output.data;
    if (item.type === "assistant_message" && !item.parentId) {
      if (item.status === "cancelled" && !item.text) takeBack(conversationId, runId, item.id);
      else noteDraft(runId, item.id, () => item.text);
    }
    if (item.type === "reasoning" && item.parentId) {
      if (terminalStatus(item.status)) helperThoughts.delete(item.id);
      else helperThoughts.add(item.id);
    }
    if (item.type === "approval_request") {
      if (!item.answer) {
        store.appendEvent(
          conversationId,
          runId,
          "approval_request",
          {
            approval_id: item.requestId,
            tool: item.kind,
            summary: item.prompt,
            owner_user_id: viewerUserId,
          },
          { status: "needs_you" },
        );
        syncRegistryStatus(registrySessionId, "needs_you", item.prompt);
      } else {
        store.appendEvent(
          conversationId,
          runId,
          "approval_decision",
          {
            approval_id: item.requestId,
            decision: item.answer.decision,
            actor_user_id: item.answer.byUser ?? viewerUserId,
          },
          { status: "running" },
        );
        syncRegistryStatus(registrySessionId, "working", "");
      }
    } else if (recordsItem(item)) {
      const waits = itemWaits(item);
      store.appendEvent(
        conversationId,
        runId,
        itemEvent,
        { item: askedOnScreen(runId) ? withoutScreen(item) : item },
        waits === undefined ? undefined : { status: waits ? "needs_you" : "running" },
      );
      if (waits !== undefined)
        syncRegistryStatus(
          registrySessionId,
          waits ? "needs_you" : "working",
          waits ? waitingFor(item) : "",
        );
    } else if (item.type === "reasoning") {
      // A whole thought adds only what its streamed text left out.
      const rest = item.text.slice(thoughtLength(conversationId, runId, item.id));
      if (rest)
        store.appendEvent(
          conversationId,
          runId,
          "reasoning_delta",
          { item_id: item.id, delta: rest },
          { status: "running" },
        );
    }
  } else if (output.type === "usage_updated") {
    store.appendEvent(conversationId, runId, usageEvent, { usage: output.data });
  }
}

/** Adds what an agent reported to its conversation. */
export function handleInvocationEvent(
  conversationId: string,
  runId: string,
  event: AiInvocationEvent,
  viewerUserId: string,
  registrySessionId?: string,
) {
  const store = useWorkspaceStructuredSessionStore.getState();
  switch (event.type) {
    case "invocation.started": {
      store.appendEvent(conversationId, runId, "running", {}, { status: "running" });
      syncRegistryStatus(registrySessionId, "working", "");
      break;
    }
    case "response.delta": {
      if (event.delta) {
        const prevLen = runStreamedLength.get(runId) ?? 0;
        runStreamedLength.set(runId, prevLen + event.delta.length);
        queueStreamDelta({
          conversationId,
          runId,
          kind: "text_delta",
          delta: event.delta,
        });
      }
      break;
    }
    case "assistant.message": {
      flushStreamDeltas(runId);
      if (event.text) {
        const prevLen = runStreamedLength.get(runId) ?? 0;
        if (event.text.length > prevLen) {
          const delta = event.text.slice(prevLen);
          runStreamedLength.set(runId, event.text.length);
          store.appendEvent(conversationId, runId, "text_delta", { delta }, { status: "running" });
        }
      }
      break;
    }
    case "tool.completed":
    case "tool.failed": {
      flushStreamDeltas(runId);
      // An agent that reports its steps whole sends each one here too.
      const run = store.sessions[conversationId]?.runs.find((entry) => entry.run.id === runId);
      if (run && recordedSteps(run.events).has(event.toolCallId)) break;
      store.appendEvent(conversationId, runId, "tool_call", {
        item_id: event.toolCallId,
        tool: event.toolName,
        arguments: event.args,
        result: askedOnScreen(runId) ? undefined : event.result,
        error: event.type === "tool.failed" ? (event.error ?? "Tool failed") : undefined,
      });
      break;
    }
    case "engine.items": {
      handleEngineOutput(conversationId, runId, event.output, viewerUserId, registrySessionId);
      break;
    }
    case "invocation.completed": {
      flushStreamDeltas(runId);
      runStreamedLength.delete(runId);
      drafts.delete(runId);
      store.appendEvent(
        conversationId,
        runId,
        "completed",
        { model: event.model },
        { status: "completed", clearActive: true, at: event.endedAtMs },
      );
      syncRegistryStatus(registrySessionId, "idle", "");
      break;
    }
    case "invocation.failed": {
      flushStreamDeltas(runId);
      runStreamedLength.delete(runId);
      drafts.delete(runId);
      store.appendEvent(
        conversationId,
        runId,
        "failed",
        { error: event.error },
        { status: "failed", clearActive: true, error: event.error, at: event.endedAtMs },
      );
      syncRegistryStatus(registrySessionId, "needs_you", event.error);
      break;
    }
    case "invocation.canceled": {
      flushStreamDeltas(runId);
      runStreamedLength.delete(runId);
      drafts.delete(runId);
      store.appendEvent(
        conversationId,
        runId,
        "canceled",
        {},
        { status: "canceled", clearActive: true, at: event.endedAtMs },
      );
      syncRegistryStatus(registrySessionId, "idle", "");
      break;
    }
    default:
      break;
  }
}
