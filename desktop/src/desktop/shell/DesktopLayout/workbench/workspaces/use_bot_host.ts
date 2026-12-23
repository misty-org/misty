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
import { botRunEvent } from "@misty/work/bots/bot_runs";
import {
  conversationTopic,
  listTurns,
  turnsSince,
} from "@misty/work/conversation/conversations_api";
import { subscribeAccountEvents } from "@/api/account_events";
import { apiRequest } from "@/api/client/request";
import type { HostEnvironmentSummary, HostProviderStatus } from "@/features/environment";
import { useSessionRegistry, type BotRecord } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { errorText } from "@/shared/lib/format";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import { useBotControllerStore } from "./bot_controller";
import { savedTurnRuns, type SavedTurn } from "./bot_thread_transcript";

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

  const botId = bot?.botId;
  const sessionId = bot?.sessionId;
  const account = bot?.account ?? "";
  // The thread is on the server, so it can be read while the Bot's computer is asleep.
  useEffect(() => {
    if (!botId || !sessionId || !account) return;
    let stopped = false;
    let change = 0;
    let reading: Promise<void> | undefined;
    let again = false;
    const read = async () => {
      const page = change
        ? await turnsSince(apiRequest, sessionId, change)
        : await listTurns(apiRequest, sessionId);
      if (stopped) return;
      change = Math.max(change, page.change);
      useBotControllerStore.getState().showSavedTurns(botId, page.turns);
    };
    const update = () => {
      if (reading) {
        again = true;
        return;
      }
      again = false;
      // Without the server, what this computer kept stays, and the next event or reconnection reads it again.
      reading = read()
        .catch(() => undefined)
        .then(() => {
          reading = undefined;
          if (again && !stopped) update();
        });
    };
    update();
    const stop = subscribeAccountEvents(account, (event) => {
      if (event.topic === "reset" || (event.topic === conversationTopic && event.id === sessionId))
        update();
    });
    window.addEventListener("online", update);
    return () => {
      stopped = true;
      window.removeEventListener("online", update);
      stop();
    };
  }, [account, botId, sessionId]);

  useEffect(() => {
    if (!bot) return;
    if (hasTauriInternals())
      void invoke<SavedTurn[]>("bot_turns_list", { sessionId: bot.sessionId })
        .then((saved) => {
          if (saved.length)
            useBotControllerStore.getState().seedBotRuns(bot.botId, savedTurnRuns(bot, saved));
        })
        .catch(() => undefined);
    void refreshHostState(false);
    if (deviceOnline) {
      void useBotControllerStore
        .getState()
        .refreshSchedules(bot)
        .catch((err: unknown) => notify({ tone: "error", message: errorText(err) }))
        .then(() => useBotControllerStore.getState().syncFromBotHost(bot.botId, bot.deviceId))
        .catch(() => {});
    }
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
            // A run from another device is read from the server as it goes.
            if (currentThread?.runs.find((entry) => entry.run.id === currentActiveId)?.saved)
              return;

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
  }, [bot, deviceOnline]);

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
