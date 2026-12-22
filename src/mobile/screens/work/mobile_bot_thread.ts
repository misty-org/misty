import { create } from "zustand";
import { apiRequest } from "@/api/client/request";
import type { HostStreamEvent } from "@/features/account/devices/remote_control";
import type {
  StructuredRunDescriptor,
  StructuredRunEvent,
} from "@/features/agents/conversations/view/structured_transcript_adapter";
import {
  isDedicatedBotHost,
  useBotsStore,
  type BotRecord,
} from "@/features/sessions/bots_store";

export type MobileBotRunStatus =
  | "accepted"
  | "streaming"
  | "needs_input"
  | "completed"
  | "failed"
  | "canceled";

export interface MobileBotRun {
  run: StructuredRunDescriptor;
  requestId: string;
  events: StructuredRunEvent[];
  nextSeq: number;
  status: MobileBotRunStatus;
}

export interface MobileBotThreadState {
  botId: string;
  runs: MobileBotRun[];
  activeRunId: string | null;
}

export interface MappedHostStructuredEvent {
  kind:
    | "running"
    | "text_delta"
    | "reasoning_delta"
    | "tool_call"
    | "approval_request"
    | "approval_decision"
    | "completed"
    | "failed"
    | "canceled";
  payload: Record<string, unknown>;
}

function makeId(prefix: string): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `${prefix}_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

/**
 * Converts structured host stream events (`engine.output`, `engine.gate`,
 * `engine.granted`, `engine.closed`, `run.interrupted`) into normalized
 * structured run events. Strictly ignores `terminal.*` and `runs.changed`.
 */
export function mapHostStreamEventToStructured(
  ev: HostStreamEvent,
  targetSessionId: string,
  targetRunId: string | undefined,
  ownerUserId: string,
): MappedHostStructuredEvent | null {
  if (ev.event === "terminal.state" || ev.event === "terminal.closed" || ev.event === "runs.changed") {
    return null;
  }

  if (ev.event === "run.interrupted") {
    if (!targetRunId || ev.run_id !== targetRunId) return null;
    return { kind: "canceled", payload: { reason: "interrupted" } };
  }

  if (ev.session !== targetSessionId) {
    return null;
  }
  if (targetRunId && "run_id" in ev && ev.run_id && ev.run_id !== targetRunId) {
    return null;
  }

  if (ev.event === "engine.gate") {
    const gate = asRecord(ev.gate) ?? {};
    const requestId =
      asString(ev.request_id) ||
      asString(gate.request_id) ||
      asString(gate.approval_id) ||
      asString(gate.id) ||
      (ev.ask !== undefined ? `ask_${ev.ask}` : makeId("apr"));
    const tool = asString(gate.tool) || asString(gate.kind) || "permission";
    const summary =
      asString(gate.summary) ||
      asString(gate.prompt) ||
      asString(gate.description) ||
      asString(gate.message) ||
      `Approve ${tool}`;
    return {
      kind: "approval_request",
      payload: {
        approval_id: requestId,
        tool,
        summary,
        owner_user_id: ownerUserId,
      },
    };
  }

  if (ev.event === "engine.granted") {
    const grant = asRecord(ev.grant) ?? {};
    const requestId =
      asString(ev.request_id) ||
      asString(grant.request_id) ||
      asString(grant.approval_id) ||
      asString(grant.id);
    if (!requestId) return null;
    const decision = asString(grant.decision) || "allow_once";
    return {
      kind: "approval_decision",
      payload: {
        approval_id: requestId,
        decision,
        actor_user_id: asString(grant.actor_user_id) || ownerUserId,
      },
    };
  }

  if (ev.event === "engine.closed") {
    const reason = (ev.reason ?? "").trim().toLowerCase();
    if (reason === "completed" || reason === "done" || reason === "ok") {
      return { kind: "completed", payload: {} };
    }
    if (reason === "canceled" || reason === "cancelled" || reason === "stopped") {
      return { kind: "canceled", payload: {} };
    }
    return {
      kind: "failed",
      payload: { error: ev.reason || "Remote engine session closed unexpectedly." },
    };
  }

  if (ev.event === "engine.output") {
    const raw = ev.output;
    if (typeof raw === "string") {
      return raw ? { kind: "text_delta", payload: { delta: raw } } : null;
    }
    const obj = asRecord(raw);
    if (!obj) return null;

    const eventType = (asString(obj.type) || asString(obj.kind) || "").toLowerCase();

    if (eventType === "item_upserted") {
      const data = asRecord(obj.data);
      if (!data) return null;
      const itemType = asString(data.type);
      if (itemType === "approval_request") {
        const answer = asRecord(data.answer);
        const requestId = asString(data.requestId) || asString(data.id) || makeId("apr");
        if (!answer) {
          return {
            kind: "approval_request",
            payload: {
              approval_id: requestId,
              tool: asString(data.kind) || "permission",
              summary: asString(data.prompt) || "Approval required",
              owner_user_id: ownerUserId,
            },
          };
        }
        return {
          kind: "approval_decision",
          payload: {
            approval_id: requestId,
            decision: asString(answer.decision) || "allow_once",
            actor_user_id: asString(answer.byUser) || ownerUserId,
          },
        };
      }
      if (itemType === "tool") {
        const status = asString(data.status);
        if (status === "completed" || status === "failed") {
          const outObj = asRecord(data.output);
          return {
            kind: "tool_call",
            payload: {
              item_id: asString(data.id) || makeId("tool"),
              tool: asString(data.name) || "tool",
              arguments: data.input ?? null,
              result: status === "failed" ? undefined : data.output,
              error:
                status === "failed" ? asString(outObj?.content) || "Tool failed" : undefined,
            },
          };
        }
        return null;
      }
      if (itemType === "reasoning") {
        const text = asString(data.text);
        return text ? { kind: "reasoning_delta", payload: { text } } : null;
      }
      if (itemType === "assistant_message") {
        const text = asString(data.text) || "";
        if (asString(data.status) === "completed") {
          return { kind: "completed", payload: { text } };
        }
        return text ? { kind: "text_delta", payload: { delta: text } } : null;
      }
      return null;
    }

    if (eventType === "item_delta") {
      const data = asRecord(obj.data);
      if (!data) return null;
      const chunk = asString(data.chunk) || asString(data.delta) || "";
      if (!chunk) return null;
      if (asString(data.field) === "reasoning") {
        return { kind: "reasoning_delta", payload: { delta: chunk } };
      }
      return { kind: "text_delta", payload: { delta: chunk } };
    }

    if (eventType === "running" || eventType === "invocation.started" || eventType === "started") {
      return {
        kind: "running",
        payload: {
          ...(asString(obj.provider) ? { provider: obj.provider } : {}),
          ...(asString(obj.model) ? { model: obj.model } : {}),
        },
      };
    }

    if (
      eventType === "text_delta" ||
      eventType === "response.delta" ||
      eventType === "assistant.delta" ||
      eventType === "delta"
    ) {
      const delta = asString(obj.delta) || asString(obj.text) || "";
      return delta ? { kind: "text_delta", payload: { delta } } : null;
    }

    if (eventType === "reasoning_delta" || eventType === "reasoning") {
      const delta = asString(obj.delta) || asString(obj.text) || "";
      return delta ? { kind: "reasoning_delta", payload: { delta } } : null;
    }

    if (eventType === "tool_call" || eventType === "tool") {
      return {
        kind: "tool_call",
        payload: {
          item_id: asString(obj.item_id) || asString(obj.id) || makeId("tool"),
          tool: asString(obj.tool) || asString(obj.name) || "tool",
          arguments: obj.arguments ?? obj.input ?? null,
          result: obj.result ?? obj.output,
          error: asString(obj.error),
        },
      };
    }

    if (eventType === "approval_request" || eventType === "approval") {
      const requestId = asString(obj.approval_id) || asString(obj.request_id) || makeId("apr");
      return {
        kind: "approval_request",
        payload: {
          approval_id: requestId,
          tool: asString(obj.tool) || "permission",
          summary:
            asString(obj.summary) ||
            asString(obj.description) ||
            asString(obj.message) ||
            "Approval required",
          owner_user_id: ownerUserId,
        },
      };
    }

    if (eventType === "approval_decision") {
      const requestId = asString(obj.approval_id) || asString(obj.request_id);
      if (!requestId) return null;
      return {
        kind: "approval_decision",
        payload: {
          approval_id: requestId,
          decision: asString(obj.decision) || "allow_once",
          actor_user_id: asString(obj.actor_user_id) || ownerUserId,
        },
      };
    }

    if (
      eventType === "completed" ||
      eventType === "turn.completed" ||
      eventType === "run.completed" ||
      eventType === "done"
    ) {
      const text = asString(obj.text) || asString(obj.reply) || "";
      return {
        kind: "completed",
        payload: text ? { text } : {},
      };
    }

    if (eventType === "failed" || eventType === "error" || eventType === "turn.failed") {
      return {
        kind: "failed",
        payload: {
          error: asString(obj.error) || asString(obj.message) || "Remote Bot run failed.",
        },
      };
    }

    if (eventType === "canceled" || eventType === "cancelled" || eventType === "stopped") {
      return { kind: "canceled", payload: {} };
    }
  }

  return null;
}

function isBotRecordLike(value: unknown): value is BotRecord {
  if (!value || typeof value !== "object") return false;
  const record = value as Partial<BotRecord>;
  return (
    typeof record.botId === "string" &&
    record.botId.trim().length > 0 &&
    typeof record.name === "string" &&
    record.name.trim().length > 0 &&
    typeof record.deviceId === "string" &&
    record.deviceId.trim().length > 0
  );
}

export async function ingestRemoteBotRecords(
  account: string,
  rawBots: readonly unknown[],
): Promise<void> {
  const store = useBotsStore.getState();
  for (const item of rawBots) {
    if (isBotRecordLike(item)) {
      if (item.archived || !isDedicatedBotHost(item.deviceId)) continue;
      const existing = store.botsById[item.botId];
      if (!existing || (item.updatedAt ?? 0) > existing.updatedAt) {
        await store
          .upsertBot({
            botId: item.botId,
            account: item.account || account || "local",
            name: item.name,
            avatar: item.avatar ?? null,
            deviceId: item.deviceId,
            deviceName: item.deviceName || item.deviceId,
            locationOverride: item.locationOverride ?? null,
            provider: item.provider || "claude",
            model: item.model || "",
            instructions: item.instructions || "",
            sessionId: item.sessionId,
          })
          .catch(() => undefined);
      }
    }
  }
}

export async function hydrateMobileBots(
  account: string,
  workSyncBots?: readonly unknown[],
): Promise<void> {
  const store = useBotsStore.getState();
  if (account && (!store.hydrated || store.account !== account)) {
    await store.hydrate(account).catch(() => undefined);
  }
  if (Array.isArray(workSyncBots) && workSyncBots.length > 0) {
    await ingestRemoteBotRecords(account, workSyncBots);
  }
  try {
    const response = await apiRequest<{ bots?: unknown[] } | unknown[]>("/me/bots");
    const rows = Array.isArray(response)
      ? response
      : Array.isArray(response?.bots)
        ? response.bots
        : [];
    if (rows.length > 0) {
      await ingestRemoteBotRecords(account, rows);
    }
  } catch {
    // Server may not expose /v1/me/bots yet; work-sync and local store remain authoritative.
  }
}

interface MobileBotThreadsStore {
  threadsByBotId: Record<string, MobileBotThreadState>;
  startRun: (
    botId: string,
    run: StructuredRunDescriptor,
    requestId: string,
  ) => void;
  appendEvent: (
    botId: string,
    runId: string,
    kind: string,
    payload: Record<string, unknown>,
  ) => void;
  reset: () => void;
}

export const useMobileBotThreadsStore = create<MobileBotThreadsStore>((set) => ({
  threadsByBotId: {},

  startRun(botId, run, requestId) {
    set((state) => {
      const existing = state.threadsByBotId[botId] ?? {
        botId,
        runs: [],
        activeRunId: null,
      };
      const createdAt = run.created_at ?? new Date().toISOString();
      const nextRun: MobileBotRun = {
        run,
        requestId,
        events: [
          {
            run_id: run.id,
            seq: 1,
            kind: "accepted",
            timestamp: createdAt,
            payload: {},
          },
        ],
        nextSeq: 2,
        status: "accepted",
      };
      return {
        threadsByBotId: {
          ...state.threadsByBotId,
          [botId]: {
            botId,
            runs: [...existing.runs, nextRun],
            activeRunId: run.id,
          },
        },
      };
    });
  },

  appendEvent(botId, runId, kind, payload) {
    set((state) => {
      const thread = state.threadsByBotId[botId];
      if (!thread) return state;
      let changed = false;
      let activeRunId = thread.activeRunId;
      const runs = thread.runs.map((entry) => {
        if (entry.run.id !== runId) return entry;
        changed = true;
        const seq = entry.nextSeq;
        const nextStatus: MobileBotRunStatus =
          kind === "completed"
            ? "completed"
            : kind === "failed"
              ? "failed"
              : kind === "canceled"
                ? "canceled"
                : kind === "approval_request"
                  ? "needs_input"
                  : "streaming";
        if (
          nextStatus === "completed" ||
          nextStatus === "failed" ||
          nextStatus === "canceled"
        ) {
          if (activeRunId === runId) activeRunId = null;
        }
        return {
          ...entry,
          events: [
            ...entry.events,
            {
              run_id: runId,
              seq,
              kind,
              timestamp: new Date().toISOString(),
              payload,
            },
          ],
          nextSeq: seq + 1,
          status: nextStatus,
        };
      });
      if (!changed) return state;
      return {
        threadsByBotId: {
          ...state.threadsByBotId,
          [botId]: {
            ...thread,
            runs,
            activeRunId,
          },
        },
      };
    });
  },

  reset() {
    set({ threadsByBotId: {} });
  },
}));
