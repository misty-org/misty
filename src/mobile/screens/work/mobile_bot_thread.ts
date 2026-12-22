import { create } from "zustand";
import { apiRequest } from "@/api/client/request";
import type { HostScheduledRun } from "@/features/account/devices/host_transport";
import type { StructuredRunDescriptor } from "@/features/agents/conversations/view/structured_transcript_adapter";
import { isDedicatedBotHost, useBotsStore, type BotRecord } from "@/features/sessions/bots_store";
import {
  withEvent,
  withRun,
  withScheduledRuns,
  type BotThreadState,
} from "@/features/sessions/bot_runs";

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
  threadsByBotId: Record<string, BotThreadState>;
  startRun: (botId: string, run: StructuredRunDescriptor, requestId: string) => void;
  appendEvent: (
    botId: string,
    runId: string,
    kind: string,
    payload: Record<string, unknown>,
  ) => void;
  showScheduledRuns: (bot: BotRecord, runs: readonly HostScheduledRun[]) => void;
  reset: () => void;
}

export const useMobileBotThreadsStore = create<MobileBotThreadsStore>((set) => {
  const change = (botId: string, next: (thread: BotThreadState) => BotThreadState) =>
    set((state) => ({
      threadsByBotId: {
        ...state.threadsByBotId,
        [botId]: next(state.threadsByBotId[botId] ?? { botId, runs: [], activeRunId: null }),
      },
    }));
  return {
    threadsByBotId: {},
    startRun: (botId, run, requestId) => change(botId, (thread) => withRun(thread, run, requestId)),
    appendEvent: (botId, runId, kind, payload) =>
      change(botId, (thread) => withEvent(thread, runId, kind, payload)),
    showScheduledRuns: (bot, runs) =>
      change(bot.botId, (thread) => withScheduledRuns(thread, runs, bot)),
    reset: () => set({ threadsByBotId: {} }),
  };
});
