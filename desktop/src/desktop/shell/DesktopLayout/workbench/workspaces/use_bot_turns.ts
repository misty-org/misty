import { useCallback, useMemo, useState } from "react";
import { notify } from "@misty/ui";
import {
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  hostStopTurn,
  type RequestAnswer,
} from "@/features/account/remote_devices";
import type { ApprovalDecision, TurnAnswers } from "@/features/agents/transcript";
import { useSessionRegistry, type BotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import { useBotControllerStore } from "./bot_controller";
import { makeBotId } from "@misty/work/bots/bot_records";

/** Sends the Bot its turns, answers what it asks and stops it. */
export function useBotTurns({
  bot,
  activeRunId,
  viewerUserId,
  deviceOnline,
  blockedMessage,
  root,
}: {
  bot: BotRecord | undefined;
  activeRunId: string | null;
  viewerUserId: string;
  deviceOnline: boolean;
  blockedMessage: string | null;
  root: string | null | undefined;
}) {
  const working = Boolean(activeRunId);
  const [composerError, setComposerError] = useState<string | null>(null);

  const answerApproval = useCallback(
    async (runId: string, requestId: string, decision: ApprovalDecision) => {
      if (!bot) return;
      const canonicalAnswer: RequestAnswer = {
        kind: "approval",
        answer:
          decision.decision === "deny_with_note" && "note" in decision && decision.note
            ? { decision: "deny_with_note", note: decision.note }
            : { decision: decision.decision },
      };
      await hostRemoteTurnAnswer(bot.deviceId, {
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
    [bot, viewerUserId],
  );

  const turnAnswers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: () => deviceOnline,
      answer: (runId, requestId, decision) => answerApproval(runId, requestId, decision),
      notesInComposer: false,
    }),
    [answerApproval, deviceOnline],
  );

  const deliverPrompt = useCallback(
    async (promptText: string) => {
      if (!bot) return;
      const text = promptText.trim();
      if (!text || working || blockedMessage) return;

      const runId = makeBotId("brun");
      const requestId = makeBotId("req");
      setComposerError(null);

      // Persist the run's request_id BEFORE calling hostRemoteTurnStart (idempotent recovery).
      useBotControllerStore.getState().startBotRun(
        bot.botId,
        {
          id: runId,
          request_id: requestId,
          owner_user_id: viewerUserId,
          actor_kind: "human",
          session_id: bot.sessionId,
          device_id: bot.deviceId,
          prompt: text,
          created_at: new Date().toISOString(),
        },
        requestId,
      );
      useSessionRegistry.getState().updateStatus(bot.sessionId, "working", "Running turn");

      try {
        const ack = await hostRemoteTurnStart(bot.deviceId, {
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
          const msg = ack.message || "Remote Bot host rejected the turn.";
          useBotControllerStore
            .getState()
            .appendBotEvent(bot.botId, runId, "failed", { error: msg });
          useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", msg);
          setComposerError(msg);
          notify({ tone: "error", message: msg });
          return;
        }

        // NEVER treat HostRemoteTurnAck as a completed assistant answer!
        // Rekey only if the host assigned a canonical run_id, and wait for structured stream events.
        if (ack.run_id && ack.run_id !== runId) {
          useBotControllerStore.getState().rekeyBotRun(bot.botId, runId, ack.run_id);
        }
      } catch (err) {
        const msg = errorText(err);
        useBotControllerStore.getState().appendBotEvent(bot.botId, runId, "failed", { error: msg });
        useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", msg);
        setComposerError(msg);
        notify({ tone: "error", message: msg });
      }
    },
    [blockedMessage, bot, root, viewerUserId, working],
  );

  const handleStop = useCallback(async () => {
    if (!bot || !activeRunId) return;
    await hostStopTurn(bot.deviceId, {
      session: bot.sessionId,
      run_id: activeRunId,
    }).catch(() => undefined);
    useBotControllerStore.getState().appendBotEvent(bot.botId, activeRunId, "canceled", {});
    useSessionRegistry.getState().updateStatus(bot.sessionId, "idle", "");
  }, [activeRunId, bot]);

  return { working, composerError, setComposerError, turnAnswers, deliverPrompt, handleStop };
}
