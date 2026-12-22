import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty/ui";
import {
  checkDeviceRunnable,
  compatibleComputers,
  computerDevicesOf,
  hostEnvironmentGet,
  hostProvidersProbe,
  hostSubscribe,
  toUnifiedDevice,
  useHostsStore,
  type HostStreamHandle,
  type HostSubscribeInitial,
} from "@/features/account/remote_devices";
import { botRunEvent, type BotThreadRun } from "@/features/agents/bot_runs";
import type { HostEnvironmentSummary, HostProviderStatus } from "@/features/environment";
import { useSessionRegistry, type BotRecord } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { errorText } from "@/shared/lib/format";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import { useBotControllerStore } from "./bot_controller";
import { botReply, savedTurnRuns, type SavedTurn } from "./bot_thread_transcript";

/** The computer a Bot runs on: whether it can work, what it holds, and what it sends as it works. */
export function useBotHost(bot: BotRecord | undefined) {
  const hosts = useHostsStore((state) => state.devices);
  const loadHosts = useHostsStore((state) => state.load);
  const [probing, setProbing] = useState(false);
  const [envSummary, setEnvSummary] = useState<HostEnvironmentSummary | null>(null);
  const [providerStatus, setProviderStatus] = useState<HostProviderStatus | null>(null);
  const streamRef = useRef<HostStreamHandle<HostSubscribeInitial> | null>(null);

  const currentDeviceId = useCurrentDeviceId();
  const remoteHost = useMemo(() => {
    if (!bot) return undefined;
    return computerDevicesOf(hosts).find((h) => h.id === bot.deviceId);
  }, [bot, hosts]);
  const unifiedHost = useMemo(
    () => (remoteHost ? toUnifiedDevice(remoteHost, currentDeviceId) : undefined),
    [remoteHost, currentDeviceId],
  );
  const swapCandidates = useMemo(
    () => compatibleComputers(hosts, currentDeviceId).filter((d) => d.id !== bot?.deviceId),
    [hosts, currentDeviceId, bot?.deviceId],
  );

  // Unified rule: any online signed-in computer (including this current device running misty-agents)
  // can host execution; offline or revoked devices remain strictly read-only until swapped.
  const compatibility = checkDeviceRunnable(unifiedHost);
  const deviceOnline = compatibility.runnable;

  const persistCompletedTurn = useCallback(
    async (targetBot: BotRecord, completedRun: BotThreadRun, assistantReply: string) => {
      if (completedRun.persistedTurnSeq !== undefined) return;
      const allRuns = useBotControllerStore.getState().threadsByBotId[targetBot.botId]?.runs ?? [];
      const turnSeq = Math.max(1, allRuns.findIndex((r) => r.run.id === completedRun.run.id) + 1);
      useBotControllerStore
        .getState()
        .markBotRunPersisted(targetBot.botId, completedRun.run.id, turnSeq);
      if (!hasTauriInternals()) return;
      await invoke("bot_turn_record", {
        turn: {
          sessionId: targetBot.sessionId,
          turnSeq,
          userPrompt: completedRun.run.prompt,
          assistantReply,
          createdAt: Date.parse(completedRun.run.created_at ?? "") || Date.now(),
        },
      }).catch(() => {});
    },
    [],
  );

  const refreshHostState = useCallback(
    async (refreshProbe = false) => {
      if (!bot) return;
      if (refreshProbe) setProbing(true);
      try {
        if (!deviceOnline) {
          setProviderStatus(null);
          setEnvSummary(null);
          return;
        }
        const [summary, statuses] = await Promise.all([
          hostEnvironmentGet(bot.deviceId),
          hostProvidersProbe(bot.deviceId, refreshProbe).then((r) => r.providers ?? []),
        ]);
        setEnvSummary(summary);
        const match =
          statuses.find((item) => item.id.toLowerCase() === bot.provider.toLowerCase()) ?? null;
        setProviderStatus(match);
      } catch {
        // Preserve stale status on transient probe failure.
      } finally {
        setProbing(false);
      }
    },
    [bot, deviceOnline],
  );

  useEffect(() => {
    void loadHosts();
  }, [loadHosts]);

  // Hydrate historical turns from Tauri context storage into the Bot's structured thread (read-only safe).
  useEffect(() => {
    if (!bot) return;
    let active = true;
    const loadHistory = async () => {
      if (!hasTauriInternals()) return;
      try {
        const saved = await invoke<SavedTurn[]>("bot_turns_list", {
          sessionId: bot.sessionId,
        });
        if (!active || saved.length === 0) {
          return;
        }
        useBotControllerStore.getState().seedBotRuns(bot.botId, savedTurnRuns(bot, saved));
      } catch {
        // Ignore hydration errors if no prior history exists.
      }
    };
    void loadHistory();
    void refreshHostState(false);
    if (deviceOnline) {
      void useBotControllerStore
        .getState()
        .refreshSchedules(bot)
        .catch((err: unknown) => notify({ tone: "error", message: errorText(err) }))
        .then(() => useBotControllerStore.getState().syncFromBotHost(bot.botId, bot.deviceId))
        .catch(() => {});
    }
    return () => {
      active = false;
    };
  }, [bot, deviceOnline, refreshHostState]);

  // Subscribe to structured remote events (engine.output, engine.gate, engine.granted, engine.closed),
  // ignoring terminal.* byte streams.
  useEffect(() => {
    if (!bot || !deviceOnline) {
      streamRef.current?.close();
      streamRef.current = null;
      return;
    }

    let cancelled = false;
    const openStream = async () => {
      try {
        const handle = await hostSubscribe(bot.deviceId, {
          onData: (ev) => {
            if (ev.event === "runs.changed") {
              // A schedule may have started or finished this Bot.
              void useBotControllerStore
                .getState()
                .syncFromBotHost(bot.botId, bot.deviceId)
                .catch(() => {});
              return;
            }
            const currentThread = useBotControllerStore.getState().threadsByBotId[bot.botId];
            const currentActiveId = currentThread?.activeRunId ?? undefined;
            if (!currentActiveId) return;

            const mapped = botRunEvent(ev, bot.sessionId, currentActiveId, bot.account || "local");
            if (!mapped) return;

            const store = useBotControllerStore.getState();
            store.appendBotEvent(bot.botId, currentActiveId, mapped.kind, mapped.payload);

            if (mapped.kind === "approval_request") {
              const summary =
                typeof mapped.payload.summary === "string"
                  ? mapped.payload.summary
                  : "Approval required";
              useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", summary);
            } else if (
              mapped.kind === "running" ||
              mapped.kind === "text_delta" ||
              mapped.kind === "message" ||
              mapped.kind === "approval_decision"
            ) {
              useSessionRegistry.getState().updateStatus(bot.sessionId, "working", "");
            } else if (mapped.kind === "completed") {
              useSessionRegistry.getState().updateStatus(bot.sessionId, "idle", "");
              const latestRun = useBotControllerStore
                .getState()
                .threadsByBotId[bot.botId]?.runs.find((r) => r.run.id === currentActiveId);
              if (latestRun) {
                void persistCompletedTurn(bot, latestRun, botReply(bot, latestRun));
              }
            } else if (mapped.kind === "failed") {
              const err =
                typeof mapped.payload.error === "string"
                  ? mapped.payload.error
                  : "Remote Bot run failed.";
              useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", err);
            } else if (mapped.kind === "canceled") {
              useSessionRegistry.getState().updateStatus(bot.sessionId, "idle", "");
            }
          },
          onClose: () => {
            streamRef.current = null;
          },
        });
        if (cancelled) {
          handle.close();
          return;
        }
        streamRef.current = handle;
      } catch {
        // Subscription will be retried when host state refreshes or on send.
      }
    };

    void openStream();
    return () => {
      cancelled = true;
      streamRef.current?.close();
      streamRef.current = null;
    };
  }, [bot, deviceOnline, persistCompletedTurn]);

  return {
    hosts,
    deviceOnline,
    swapCandidates,
    probing,
    envSummary,
    providerStatus,
    refreshHostState,
  };
}
