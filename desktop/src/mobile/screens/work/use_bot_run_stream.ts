import { useEffect, useRef } from "react";
import {
  hostSubscribe,
  type HostStreamHandle,
  type HostSubscribeInitial,
} from "@/features/account/remote_devices";
import { botRunEvent } from "@misty/work/bots/bot_runs";
import type { BotRecord } from "@/features/sessions/bots_store";
import { useSessionRegistry } from "@/features/sessions/session_registry";
import { useMobileBotThreadsStore } from "./mobile_bot_thread";

/** Follows the Bot's computer while it is online, adding its active run's events to the thread. */
export function useBotRunStream({
  bot,
  deviceOnline,
  viewerUserId,
  onRunsChanged,
}: {
  bot: BotRecord | undefined;
  deviceOnline: boolean;
  viewerUserId: string;
  onRunsChanged: () => Promise<void>;
}) {
  const streamRef = useRef<HostStreamHandle<HostSubscribeInitial> | null>(null);

  useEffect(() => {
    if (!bot || !bot.deviceId || !deviceOnline) {
      streamRef.current?.close();
      streamRef.current = null;
      return;
    }
    const targetDeviceId = bot.deviceId;

    let cancelled = false;
    const openStream = async () => {
      try {
        const handle = await hostSubscribe(targetDeviceId, {
          onData: (ev) => {
            if (cancelled) return;
            if (ev.event === "runs.changed") {
              // A schedule may have started or finished this Bot.
              void onRunsChanged();
              return;
            }
            const currentActiveId =
              useMobileBotThreadsStore.getState().threadsByBotId[bot.botId]?.activeRunId ??
              undefined;
            if (!currentActiveId) return;
            const mapped = botRunEvent(ev, bot.sessionId, currentActiveId, viewerUserId);
            if (!mapped) return;
            useMobileBotThreadsStore
              .getState()
              .appendEvent(bot.botId, currentActiveId, mapped.kind, mapped.payload);

            if (mapped.kind === "approval_request") {
              useSessionRegistry
                .getState()
                .updateStatus(
                  bot.sessionId,
                  "needs_you",
                  String(mapped.payload.summary ?? "Approval required"),
                );
            } else if (
              mapped.kind === "running" ||
              mapped.kind === "text_delta" ||
              mapped.kind === "message" ||
              mapped.kind === "reasoning_delta" ||
              mapped.kind === "tool_call" ||
              mapped.kind === "approval_decision"
            ) {
              useSessionRegistry.getState().updateStatus(bot.sessionId, "working", "");
            } else if (mapped.kind === "completed" || mapped.kind === "canceled") {
              useSessionRegistry.getState().updateStatus(bot.sessionId, "idle", "");
            } else if (mapped.kind === "failed") {
              const err =
                typeof mapped.payload.error === "string"
                  ? mapped.payload.error
                  : "Remote Bot run failed.";
              useSessionRegistry.getState().updateStatus(bot.sessionId, "needs_you", err);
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
        // Subscription will be retried on host reconnect or send.
      }
    };

    void openStream();
    return () => {
      cancelled = true;
      streamRef.current?.close();
      streamRef.current = null;
    };
  }, [bot, deviceOnline, viewerUserId, onRunsChanged]);
}
