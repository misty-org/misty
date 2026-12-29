import {
  itemEvent,
  itemWaits,
  recordedSteps,
  recordsItem,
  usageEvent,
} from "@misty/work/turns/recorded_items";
import type { Item } from "@misty/work/turns/turn_item_types";
import type { AiInvocationEvent, EngineOutput } from "@/features/agents/transcript";
import { useSessionRegistry, type UnifiedSessionStatus } from "@/features/sessions";
import {
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
} from "./workspace_structured_session_store";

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

/** How much of one thought its run already holds. */
const thoughtLength = (conversationId: string, runId: string, itemId: string) =>
  (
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

function handleEngineOutput(
  conversationId: string,
  runId: string,
  output: EngineOutput,
  viewerUserId: string,
  registrySessionId?: string,
) {
  const store = useWorkspaceStructuredSessionStore.getState();
  if (output.type === "item_upserted") {
    const item = output.data;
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
        { item },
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
  } else if (output.type === "item_delta") {
    if (output.data.field === "reasoning" && output.data.chunk) {
      store.appendEvent(
        conversationId,
        runId,
        "reasoning_delta",
        { item_id: output.data.itemId, delta: output.data.chunk },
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
        store.appendEvent(
          conversationId,
          runId,
          "text_delta",
          { delta: event.delta },
          { status: "running" },
        );
      }
      break;
    }
    case "assistant.message": {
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
      // An agent that reports its steps whole sends each one here too.
      const run = store.sessions[conversationId]?.runs.find((entry) => entry.run.id === runId);
      if (run && recordedSteps(run.events).has(event.toolCallId)) break;
      store.appendEvent(conversationId, runId, "tool_call", {
        item_id: event.toolCallId,
        tool: event.toolName,
        arguments: event.args,
        result: event.result,
        error: event.type === "tool.failed" ? (event.error ?? "Tool failed") : undefined,
      });
      break;
    }
    case "engine.items": {
      handleEngineOutput(conversationId, runId, event.output, viewerUserId, registrySessionId);
      break;
    }
    case "invocation.completed": {
      runStreamedLength.delete(runId);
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
      runStreamedLength.delete(runId);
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
      runStreamedLength.delete(runId);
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
