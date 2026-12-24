import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  hostEnvironmentGet,
  hostProvidersProbe,
  hostSubscribe,
  useHostsStore,
  type HostStreamHandle,
  type HostSubscribeInitial,
} from "@/features/account/remote_devices";
import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import { botRunEvent } from "@misty/work/bots/bot_runs";
import {
  conversationTopic,
  listTurns,
  turnsSince,
} from "@misty/work/conversation/conversations_api";
import { listReachableDevices } from "@misty/work/devices/device_picker";
import { createDeviceTrustApi } from "@misty/work/devices/device_trust_api";
import type { TrustedDeviceRecord } from "@misty/work/devices/device_trust_types";
import { listQueuedMessages, queuedMessageTopic } from "@misty/work/host/queued_messages";
import { subscribeAccountEvents } from "@/api/account_events";
import { apiRequest } from "@/api/client/request";
import type { HostEnvironmentSummary, HostProviderStatus } from "@/features/environment";
import { useSessionRegistry, type StoredBotRecord } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { fallbackTrustedDevices } from "@/desktop/shell/DesktopLayout/workbench/bot_card_draft";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import { useBotControllerStore } from "./bot_controller";
import { savedTurnRuns, type SavedTurn } from "./bot_thread_transcript";

/**
 * Observes a Bot's reachable computers, server turns, jobs, pending approval questions,
 * queued messages, and live host event stream for the currently chosen execution device.
 */
export function useBotHost(bot: StoredBotRecord | undefined, chosenDeviceId?: string | null) {
  const hosts = useHostsStore((state) => state.devices);
  const loadHosts = useHostsStore((state) => state.load);
  const currentDeviceId = useCurrentDeviceId();
  const [trustedDevices, setTrustedDevices] = useState<TrustedDeviceRecord[]>([]);
  const [probing, setProbing] = useState(false);
  const [envSummary, setEnvSummary] = useState<HostEnvironmentSummary | null>(null);
  const [providerStatus, setProviderStatus] = useState<HostProviderStatus | null>(null);
  const streamRef = useRef<HostStreamHandle<HostSubscribeInitial> | null>(null);

  const effectiveTrusted = useMemo(
    () =>
      trustedDevices.length > 0 ? trustedDevices : fallbackTrustedDevices(hosts, currentDeviceId),
    [trustedDevices, hosts, currentDeviceId],
  );

  const reachableOptions = useMemo(
    () =>
      listReachableDevices(effectiveTrusted, {
        currentDesktopDeviceId: currentDeviceId,
        provider: bot?.provider,
        needsBrowser: Boolean(bot?.card?.open_web_enabled || bot?.card?.sites.length),
        needsCommandLock: Boolean(bot?.card?.command_line_enabled),
        requireConfirmed: false,
      }),
    [
      effectiveTrusted,
      currentDeviceId,
      bot?.provider,
      bot?.card?.open_web_enabled,
      bot?.card?.sites.length,
      bot?.card?.command_line_enabled,
    ],
  );

  const targetDeviceId = chosenDeviceId ?? bot?.default_device_id ?? null;
  const targetOption = useMemo(
    () =>
      targetDeviceId
        ? (reachableOptions.find((item) => item.device.device_id === targetDeviceId) ?? null)
        : null,
    [reachableOptions, targetDeviceId],
  );
  const targetDeviceName = useMemo(() => {
    if (!targetDeviceId) return "";
    const found = effectiveTrusted.find((item) => item.device_id === targetDeviceId);
    return found?.name || bot?.deviceName || targetDeviceId;
  }, [bot?.deviceName, effectiveTrusted, targetDeviceId]);

  const deviceOnline = Boolean(targetOption);

  const refreshServerState = useCallback(async () => {
    if (!bot) return;
    const jobsApi = createBotJobsApi(apiRequest);
    const [jobs, questions, queued] = await Promise.all([
      jobsApi.listJobs(bot.botId, { limit: 25 }).catch(() => null),
      jobsApi.listQuestions({ botId: bot.botId, state: "pending" }).catch(() => null),
      listQueuedMessages(apiRequest, { session: bot.sessionId }).catch(() => null),
    ]);
    const store = useBotControllerStore.getState();
    if (jobs) store.setJobs(bot.botId, jobs);
    if (questions) store.setQuestions(bot.botId, questions);
    if (queued) store.setWaitingQueue(bot.botId, queued);
  }, [bot]);

  const refreshHostState = useCallback(
    async (refreshProbe = false) => {
      if (!bot) return;
      if (refreshProbe) setProbing(true);
      try {
        await Promise.all([
          createDeviceTrustApi(apiRequest)
            .listDevices()
            .then((rows) => setTrustedDevices(rows))
            .catch(() => undefined),
          refreshServerState(),
        ]);
        if (!deviceOnline || !targetDeviceId) {
          setProviderStatus(null);
          setEnvSummary(null);
          return;
        }
        const [summary, statuses] = await Promise.all([
          hostEnvironmentGet(targetDeviceId),
          hostProvidersProbe(targetDeviceId, refreshProbe).then((r) => r.providers ?? []),
        ]);
        setEnvSummary(summary);
        const match =
          statuses.find((item) => item.id.toLowerCase() === bot.provider.toLowerCase()) ?? null;
        setProviderStatus(match);
      } catch {
        // Keep last observed host status on transient network failures.
      } finally {
        setProbing(false);
      }
    },
    [bot, deviceOnline, refreshServerState, targetDeviceId],
  );

  useEffect(() => {
    void loadHosts();
    let active = true;
    void createDeviceTrustApi(apiRequest)
      .listDevices()
      .then((rows) => {
        if (active) setTrustedDevices(rows);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [loadHosts]);

  const botId = bot?.botId;
  const sessionId = bot?.sessionId;
  const account = bot?.account ?? "";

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
      reading = read()
        .catch(() => undefined)
        .then(() => {
          reading = undefined;
          if (again && !stopped) update();
        });
    };
    update();
    void refreshServerState();
    const stop = subscribeAccountEvents(account, (event) => {
      if (
        event.topic === "reset" ||
        (event.topic === conversationTopic && event.id === sessionId)
      ) {
        update();
      }
      if (
        event.topic === "reset" ||
        event.topic === queuedMessageTopic ||
        event.topic === "bot" ||
        event.topic === "bot_job" ||
        event.topic === "bot_question"
      ) {
        void refreshServerState();
      }
    });
    window.addEventListener("online", update);
    return () => {
      stopped = true;
      window.removeEventListener("online", update);
      stop();
    };
  }, [account, botId, refreshServerState, sessionId]);

  useEffect(() => {
    if (!bot) return;
    if (hasTauriInternals()) {
      void invoke<SavedTurn[]>("bot_turns_list", { sessionId: bot.sessionId })
        .then((saved) => {
          if (saved.length) {
            useBotControllerStore.getState().seedBotRuns(bot.botId, savedTurnRuns(bot, saved));
          }
        })
        .catch(() => undefined);
    }
    void refreshHostState(false);
  }, [bot, refreshHostState]);

  useEffect(() => {
    if (!bot || !deviceOnline || !targetDeviceId) {
      streamRef.current?.close();
      streamRef.current = null;
      return;
    }

    let cancelled = false;
    const openStream = async () => {
      try {
        const handle = await hostSubscribe(targetDeviceId, {
          onData: (ev) => {
            const store = useBotControllerStore.getState();
            if (store.reconnectingByBotId[bot.botId]) {
              store.setReconnecting(bot.botId, null);
            }
            if (ev.event === "runs.changed") {
              void refreshServerState();
              return;
            }
            const currentThread = store.threadsByBotId[bot.botId];
            const currentActiveId = currentThread?.activeRunId ?? undefined;
            if (!currentActiveId) return;
            if (currentThread?.runs.find((entry) => entry.run.id === currentActiveId)?.saved) {
              return;
            }

            const mapped = botRunEvent(ev, bot.sessionId, currentActiveId, bot.account || "local");
            if (!mapped) return;

            store.appendBotEvent(bot.botId, currentActiveId, mapped.kind, mapped.payload);

            if (mapped.kind === "approval_request") {
              const summary =
                typeof mapped.payload.summary === "string"
                  ? mapped.payload.summary
                  : "Approval required";
              useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", summary);
              void refreshServerState();
            } else if (
              mapped.kind === "running" ||
              mapped.kind === "text_delta" ||
              mapped.kind === "message" ||
              mapped.kind === "approval_decision"
            ) {
              useSessionRegistry.getState().updateStatus(bot.sessionId, "working", "");
            } else if (mapped.kind === "completed") {
              useSessionRegistry.getState().updateStatus(bot.sessionId, "idle", "");
              void refreshServerState();
            } else if (mapped.kind === "failed") {
              const err =
                typeof mapped.payload.error === "string"
                  ? mapped.payload.error
                  : "Remote Bot run failed.";
              useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", err);
              void refreshServerState();
            } else if (mapped.kind === "canceled") {
              useSessionRegistry.getState().updateStatus(bot.sessionId, "idle", "");
              void refreshServerState();
            }
          },
          onClose: () => {
            streamRef.current = null;
            if (cancelled) return;
            const store = useBotControllerStore.getState();
            if (store.threadsByBotId[bot.botId]?.activeRunId) {
              store.setReconnecting(bot.botId, {
                deviceId: targetDeviceId,
                deviceLabel: targetDeviceName || targetDeviceId,
              });
            }
          },
        });
        if (cancelled) {
          handle.close();
          return;
        }
        streamRef.current = handle;
        useBotControllerStore.getState().setReconnecting(bot.botId, null);
      } catch {
        // Subscription retries on next host refresh or turn dispatch.
      }
    };

    void openStream();
    return () => {
      cancelled = true;
      streamRef.current?.close();
      streamRef.current = null;
    };
  }, [bot, deviceOnline, refreshServerState, targetDeviceId, targetDeviceName]);

  return {
    hosts,
    trustedDevices: effectiveTrusted,
    reachableOptions,
    targetDeviceId,
    targetDeviceName,
    deviceOnline,
    probing,
    envSummary,
    providerStatus,
    refreshHostState,
    refreshServerState,
  };
}
