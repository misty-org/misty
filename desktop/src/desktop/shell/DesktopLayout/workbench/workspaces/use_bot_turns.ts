import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import { makeBotId } from "@misty/work/bots/bot_records";
import { hostSteerTurn } from "@misty/work/host/host_requests";
import { sendQueuedMessage } from "@misty/work/host/queued_messages";
import { refusedByHost } from "@misty/work/host/refused";
import { apiRequest } from "@/api/client/request";
import { resolveAPIBase } from "@/api/deployment/api";
import {
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  hostStopTurn,
  type RequestAnswer,
} from "@/features/account/remote_devices";
import type { ApprovalDecision, TurnAnswers } from "@/features/agents/transcript";
import { useSessionRegistry, type StoredBotRecord } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { errorText } from "@/shared/lib/format";
import { useBotControllerStore, type BotBusyQueueItem, type BotStopStatus } from "./bot_controller";

const STOP_ESCALATE_MS = 10_000;
const EMPTY_BUSY_QUEUE: BotBusyQueueItem[] = [];

export function formatStopStatus(status: BotStopStatus | null): string | null {
  if (!status) return null;
  if (!status.hostResponded) {
    return `Stopping when ${status.deviceLabel} answers`;
  }
  if (status.escalated) {
    return `Force stopping on ${status.deviceLabel}`;
  }
  return "Stopping";
}

async function signHostProof(params: {
  requestId: string;
  targetDeviceId: string;
  op: string;
  args: string;
}): Promise<string> {
  return invoke<string>("auth_host_proof", {
    apiBase: await resolveAPIBase(),
    requestId: params.requestId,
    targetDeviceId: params.targetDeviceId,
    op: params.op,
    args: params.args,
  });
}

/**
 * Manages Bot turns with:
 * - Busy queue (messages sent while working are NEVER dropped; they join at next pause or queue as a new job)
 * - "Tell it now" immediate interrupt & continue
 * - Honest Stop (never fabricates local "canceled"; shows Stopping / Stopping when <Device> answers until host confirms termination, escalating to `force: true` on second press or timeout)
 */
export function useBotTurns({
  bot,
  activeRunId,
  viewerUserId,
  selectedDeviceId,
  selectedDeviceName,
  deviceOnline,
  root,
}: {
  bot: StoredBotRecord | undefined;
  activeRunId: string | null;
  viewerUserId: string;
  selectedDeviceId: string | null;
  selectedDeviceName: string;
  deviceOnline: boolean;
  root: string | null | undefined;
}) {
  const botId = bot?.botId ?? "";
  const working = Boolean(activeRunId);
  const stopping = useBotControllerStore((state) =>
    botId ? (state.stoppingByBotId[botId] ?? null) : null,
  );
  const busyQueue = useBotControllerStore(
    (state) => (botId ? state.busyQueueByBotId[botId] : undefined) ?? EMPTY_BUSY_QUEUE,
  );
  const [composerError, setComposerError] = useState<string | null>(null);
  const escalateTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const prevActiveRunRef = useRef<string | null>(activeRunId);

  const clearEscalateTimer = useCallback(() => {
    if (escalateTimerRef.current !== null) {
      clearTimeout(escalateTimerRef.current);
      escalateTimerRef.current = null;
    }
  }, []);

  useEffect(() => clearEscalateTimer, [clearEscalateTimer]);

  // Clear escalation timer once the active run genuinely ends on the host.
  useEffect(() => {
    if (!stopping) clearEscalateTimer();
  }, [clearEscalateTimer, stopping]);

  const effectiveDeviceId = selectedDeviceId || bot?.default_device_id || null;
  const effectiveDeviceLabel =
    selectedDeviceName || bot?.deviceName || effectiveDeviceId || "device";

  const answerApproval = useCallback(
    async (runId: string, requestId: string, decision: ApprovalDecision) => {
      if (!bot || !effectiveDeviceId) return;
      const canonicalAnswer: RequestAnswer = {
        kind: "approval",
        answer:
          decision.decision === "deny_with_note" && "note" in decision && decision.note
            ? { decision: "deny_with_note", note: decision.note }
            : { decision: decision.decision },
      };
      await hostRemoteTurnAnswer(effectiveDeviceId, {
        session: bot.sessionId,
        request_id: requestId,
        answer: canonicalAnswer,
      });
      useBotControllerStore.getState().appendBotEvent(bot.botId, runId, "approval_decision", {
        approval_id: requestId,
        decision: decision.decision,
        actor_user_id: viewerUserId,
      });
      useSessionRegistry.getState().updateStatus(bot.sessionId, "working", "");
    },
    [bot, effectiveDeviceId, viewerUserId],
  );

  const turnAnswers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: () => deviceOnline,
      answer: (runId, requestId, decision) => answerApproval(runId, requestId, decision),
      notesInComposer: false,
    }),
    [answerApproval, deviceOnline],
  );

  const startLiveTurn = useCallback(
    async (text: string, targetDeviceId: string) => {
      if (!bot) return;
      const runId = makeBotId("brun");
      const requestId = makeBotId("req");
      setComposerError(null);

      useBotControllerStore.getState().startBotRun(
        bot.botId,
        {
          id: runId,
          request_id: requestId,
          owner_user_id: viewerUserId,
          actor_kind: "human",
          session_id: bot.sessionId,
          device_id: targetDeviceId,
          prompt: text,
          created_at: new Date().toISOString(),
        },
        requestId,
      );
      useSessionRegistry.getState().updateStatus(bot.sessionId, "working", "Running turn");

      // The host uses the run's id for the job too, so both sides write to one record.
      const jobs = createBotJobsApi(apiRequest);
      const created = jobs
        .createJob(bot.botId, {
          id: runId,
          session_id: bot.sessionId,
          device_id: targetDeviceId,
          card_version: bot.card_version || 1,
          title: text.slice(0, 120),
          origin_kind: "user",
        })
        .then((job) => useBotControllerStore.getState().upsertJob(bot.botId, job))
        .catch(() => undefined);
      // A turn the host refused never reports an end, so its job is closed here.
      const closeJob = (reason: string) =>
        void created
          .then(() => jobs.stopJob(bot.botId, runId, reason))
          .then((job) => useBotControllerStore.getState().upsertJob(bot.botId, job))
          .catch(() => undefined);

      try {
        const ack = await hostRemoteTurnStart(targetDeviceId, {
          session: bot.sessionId,
          run_id: runId,
          request_id: requestId,
          client_message_id: requestId,
          provider: bot.provider,
          model: bot.model || undefined,
          location: bot.locationOverride || root || undefined,
          instructions: bot.instructions || undefined,
          prompt: text,
        });

        if (!ack.accepted) {
          const msg = ack.message || "Bot host rejected the turn.";
          useBotControllerStore
            .getState()
            .appendBotEvent(bot.botId, runId, "failed", { error: msg });
          closeJob(msg);
          useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", msg);
          setComposerError(msg);
          notify({ tone: "error", message: msg });
          return;
        }

        if (ack.run_id && ack.run_id !== runId) {
          useBotControllerStore.getState().rekeyBotRun(bot.botId, runId, ack.run_id);
        }
      } catch (err) {
        const msg = errorText(err);
        useBotControllerStore.getState().appendBotEvent(bot.botId, runId, "failed", { error: msg });
        if (refusedByHost(err)) closeJob(msg);
        useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", msg);
        setComposerError(msg);
        notify({ tone: "error", message: msg });
      }
    },
    [bot, root, viewerUserId],
  );

  // Drain queued busy messages automatically as soon as an active run completes cleanly.
  useEffect(() => {
    const previousRun = prevActiveRunRef.current;
    prevActiveRunRef.current = activeRunId;
    if (!bot || !previousRun || activeRunId) return;
    const next = useBotControllerStore.getState().popNextBusyMessage(bot.botId);
    if (!next) return;
    const target = next.deviceId || effectiveDeviceId;
    if (!target) return;
    void startLiveTurn(next.text, target);
  }, [activeRunId, bot, effectiveDeviceId, startLiveTurn]);

  const deliverPrompt = useCallback(
    async (
      promptText: string,
      options: { mode?: "next_pause" | "new_job"; deviceId?: string | null } = {},
    ): Promise<boolean> => {
      if (!bot) return false;
      const text = promptText.trim();
      if (!text) return false;

      const targetDeviceId = options.deviceId ?? effectiveDeviceId;
      if (!targetDeviceId) {
        setComposerError("Choose a device before sending.");
        return false;
      }
      setComposerError(null);

      // When the Bot is busy, NEVER drop the message!
      if (working && activeRunId) {
        const mode = options.mode ?? "next_pause";
        const itemId = makeBotId("bq");
        if (mode === "next_pause" && deviceOnline) {
          try {
            await hostSteerTurn(targetDeviceId, {
              run_id: activeRunId,
              text,
              client_message_id: itemId,
            });
            return true;
          } catch {
            // Host steer unavailable; keep the message queued for next pause so it is never dropped.
          }
        }
        useBotControllerStore.getState().enqueueBusyMessage(bot.botId, {
          id: itemId,
          text,
          mode,
          deviceId: targetDeviceId,
          createdAt: Date.now(),
        });
        return true;
      }

      // If target device is offline, leave a signed queued message so it waits explicitly for that device.
      if (!deviceOnline) {
        try {
          await sendQueuedMessage(apiRequest, signHostProof, {
            computerId: targetDeviceId,
            op: "bot.message",
            args: {
              session: bot.sessionId,
              text,
              provider: bot.provider,
              model: bot.model || undefined,
              location: bot.locationOverride || undefined,
              instructions: bot.instructions || undefined,
            },
          });
          notify({ message: `Waiting for ${effectiveDeviceLabel}.` });
          return true;
        } catch (err) {
          const msg = errorText(err);
          setComposerError(msg);
          notify({ tone: "error", message: msg });
          return false;
        }
      }

      await startLiveTurn(text, targetDeviceId);
      return true;
    },
    [
      activeRunId,
      bot,
      deviceOnline,
      effectiveDeviceId,
      effectiveDeviceLabel,
      startLiveTurn,
      working,
    ],
  );

  const enqueueNewJob = useCallback(
    (promptText: string) => deliverPrompt(promptText, { mode: "new_job" }),
    [deliverPrompt],
  );

  const triggerStop = useCallback(
    async (forceRequested: boolean) => {
      if (!bot || !activeRunId || !effectiveDeviceId) return;
      const store = useBotControllerStore.getState();
      const existingStop = store.stoppingByBotId[bot.botId];
      const escalate =
        forceRequested || Boolean(existingStop && existingStop.runId === activeRunId);

      // NEVER fabricate local "canceled" state — mark stopping and wait for host confirmation!
      const nextStatus: BotStopStatus = {
        runId: activeRunId,
        deviceId: effectiveDeviceId,
        deviceLabel: effectiveDeviceLabel,
        startedAt: existingStop?.startedAt ?? Date.now(),
        escalated: escalate,
        hostResponded: existingStop?.hostResponded ?? false,
      };
      store.setStopping(bot.botId, nextStatus);

      try {
        await hostStopTurn(effectiveDeviceId, {
          session: bot.sessionId,
          run_id: activeRunId,
          force: escalate,
        });
        const latest = useBotControllerStore.getState().stoppingByBotId[bot.botId];
        if (latest && latest.runId === activeRunId) {
          store.setStopping(bot.botId, { ...latest, hostResponded: true, escalated: escalate });
        }
      } catch {
        // Host did not answer — truthfully report "Stopping when <Device> answers".
        const latest = useBotControllerStore.getState().stoppingByBotId[bot.botId];
        if (latest && latest.runId === activeRunId) {
          store.setStopping(bot.botId, { ...latest, hostResponded: false, escalated: escalate });
        }
      }

      if (!escalate) {
        clearEscalateTimer();
        escalateTimerRef.current = setTimeout(() => {
          const current = useBotControllerStore.getState();
          const stillStopping = current.stoppingByBotId[bot.botId];
          const stillActive = current.threadsByBotId[bot.botId]?.activeRunId;
          if (stillStopping && stillStopping.runId === activeRunId && stillActive === activeRunId) {
            void triggerStop(true);
          }
        }, STOP_ESCALATE_MS);
      }
    },
    [activeRunId, bot, clearEscalateTimer, effectiveDeviceId, effectiveDeviceLabel],
  );

  const handleStop = useCallback(() => triggerStop(false), [triggerStop]);

  const tellItNow = useCallback(
    async (promptText: string, queueItemId?: string): Promise<boolean> => {
      if (!bot) return false;
      const text = promptText.trim();
      if (!text) return false;
      const targetDeviceId = effectiveDeviceId;
      if (!targetDeviceId) {
        setComposerError("Choose a device before sending.");
        return false;
      }
      setComposerError(null);
      const store = useBotControllerStore.getState();
      if (queueItemId) store.removeBusyMessage(bot.botId, queueItemId);

      if (!working || !activeRunId) {
        await startLiveTurn(text, targetDeviceId);
        return true;
      }

      // Queue as the very next turn, then interrupt the active turn so it continues with this message right away.
      store.enqueueBusyMessage(bot.botId, {
        id: makeBotId("now"),
        text,
        mode: "next_pause",
        deviceId: targetDeviceId,
        createdAt: Date.now(),
      });
      await triggerStop(false);
      return true;
    },
    [activeRunId, bot, effectiveDeviceId, startLiveTurn, triggerStop, working],
  );

  const removeBusyMessage = useCallback(
    (itemId: string) => {
      if (!bot) return;
      useBotControllerStore.getState().removeBusyMessage(bot.botId, itemId);
    },
    [bot],
  );

  return {
    working,
    stopping,
    stopLabel: formatStopStatus(stopping),
    busyQueue,
    composerError,
    setComposerError,
    turnAnswers,
    deliverPrompt,
    enqueueNewJob,
    tellItNow,
    removeBusyMessage,
    handleStop,
  };
}
