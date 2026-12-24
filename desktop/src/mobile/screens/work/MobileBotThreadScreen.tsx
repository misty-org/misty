import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Bot, ShieldAlert, Square } from "lucide-react";
import {
  Badge,
  BotIcon,
  Button,
  ChannelWelcome,
  ComposerDock,
  EmptyState,
  MessageComposer,
  MessageComposerSend,
  StackPage,
  Surface,
  Text,
  notify,
  useHideTabBar,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useHostsStore,
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  hostStopTurn,
  type RequestAnswer,
} from "@/features/account/remote_devices";
import type { BotThreadRun } from "@misty/work/bots/bot_runs";
import { buildStructuredTranscript } from "@/features/agents/transcript";
import { useBotsStore } from "@/features/sessions/bots_store";
import { useSessionRegistry } from "@/features/sessions/session_registry";
import { errorText } from "@/shared/lib/format";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";
import {
  AgentTurnContent,
  type MobileApprovalDecision,
  type MobileTurnItem,
} from "./AgentTurnCard";
import { BotDelegationList } from "./BotDelegationList";
import { useMobileBotThreadsStore } from "./mobile_bot_thread";
import { useBotDelegations } from "./use_bot_delegations";
import { useBotRunStream } from "./use_bot_run_stream";

const EMPTY_RUNS: BotThreadRun[] = [];

function makeId(prefix: string): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `${prefix}_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}

export function MobileBotThreadScreen({ botId, hostId }: { botId: string; hostId?: string }) {
  useHideTabBar();

  const { user } = useAuth();
  const bot = useBotsStore((state) => state.botsById[botId]);
  const hosts = useHostsStore((state) => state.devices);
  const loadHosts = useHostsStore((state) => state.load);
  const threadState = useMobileBotThreadsStore((state) => state.threadsByBotId[botId]);

  const runs = threadState?.runs ?? EMPTY_RUNS;
  const activeRunId = threadState?.activeRunId ?? null;

  const [draft, setDraft] = useState("");
  const [composerError, setComposerError] = useState<string | null>(null);
  const transcriptRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    installRemoteControlRealtime();
    void loadHosts();
  }, [loadHosts]);

  const botBelongsToViewer = Boolean(
    bot && (!user?.id || !bot.account || bot.account === "local" || bot.account === user.id),
  );
  const hostMismatch = Boolean(bot && hostId && bot.deviceId !== hostId);
  const visibleBot = botBelongsToViewer && !hostMismatch ? bot : undefined;

  const remoteHost = useMemo(() => {
    if (!visibleBot) return undefined;
    return computerDevicesOf(hosts).find((h) => h.id === visibleBot.deviceId);
  }, [visibleBot, hosts]);

  const deviceOnline = Boolean(remoteHost?.online && remoteHost?.remote_control);
  const viewerUserId = user?.id || visibleBot?.account || "local";

  const { delegations, syncBot, answerDelegation, cancelDelegation } = useBotDelegations(
    visibleBot,
    deviceOnline,
  );
  useBotRunStream({ bot: visibleBot, deviceOnline, viewerUserId, onRunsChanged: syncBot });

  const adaptedRuns = useMemo(() => {
    if (!visibleBot) return [];
    return runs.map((entry) => {
      const result = buildStructuredTranscript({
        sessionId: visibleBot.sessionId,
        title: visibleBot.name,
        viewerUserId,
        promptAuthor: {
          id: viewerUserId,
          name: "You",
          role: "human",
        },
        run: entry.run,
        events: entry.events,
        defaultAssistant: {
          id: visibleBot.botId,
          name: visibleBot.name,
          role: "bot",
          engine: visibleBot.provider,
        },
      });
      const assistantMessage = result.conversation.messages.find((m) => m.role === "assistant");
      return {
        entry,
        result,
        assistantText: assistantMessage?.content ?? "",
        live:
          entry.status === "accepted" ||
          entry.status === "streaming" ||
          entry.status === "needs_input",
      };
    });
  }, [visibleBot, runs, viewerUserId]);

  useLayoutEffect(() => {
    if (transcriptRef.current) {
      transcriptRef.current.scrollTop = transcriptRef.current.scrollHeight;
    }
  }, [adaptedRuns.length, activeRunId]);

  const answerApproval = useCallback(
    async (runId: string, requestId: string, decision: MobileApprovalDecision) => {
      if (!visibleBot || !visibleBot.deviceId || !deviceOnline) return;
      const canonicalAnswer: RequestAnswer = {
        kind: "approval",
        answer:
          decision.decision === "deny_with_note" && "note" in decision && decision.note
            ? { decision: "deny_with_note", note: decision.note }
            : { decision: decision.decision },
      };
      await hostRemoteTurnAnswer(visibleBot.deviceId, {
        session: visibleBot.sessionId,
        request_id: requestId,
        answer: canonicalAnswer,
      });
      useMobileBotThreadsStore
        .getState()
        .appendEvent(visibleBot.botId, runId, "approval_decision", {
          approval_id: requestId,
          decision: decision.decision,
          actor_user_id: viewerUserId,
        });
      useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "working", "");
    },
    [visibleBot, deviceOnline, viewerUserId],
  );

  const working = Boolean(activeRunId);
  const hostName = remoteHost?.name || visibleBot?.deviceName || visibleBot?.deviceId || "Device";

  const blockedMessage = !visibleBot
    ? null
    : !deviceOnline
      ? `Dedicated Bot computer "${hostName}" is offline (read-only). Misty will not silently fall back to another device.`
      : null;

  const deliverPrompt = useCallback(
    async (promptText: string) => {
      if (!visibleBot) return;
      const text = promptText.trim();
      if (!text) return;
      if (blockedMessage) {
        setComposerError(blockedMessage);
        return;
      }

      setComposerError(null);
      const runId = makeId("botrun");
      const requestId = makeId("req");
      const createdAt = new Date().toISOString();

      useMobileBotThreadsStore.getState().startRun(
        visibleBot.botId,
        {
          id: runId,
          request_id: requestId,
          owner_user_id: viewerUserId,
          actor_kind: "human",
          session_id: visibleBot.sessionId,
          device_id: visibleBot.deviceId ?? undefined,
          prompt: text,
          created_at: createdAt,
        },
        requestId,
      );
      useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "working", "");

      try {
        if (!visibleBot.deviceId) {
          throw new Error("Choose a device for this Bot first.");
        }
        const ack = await hostRemoteTurnStart(visibleBot.deviceId, {
          session: visibleBot.sessionId,
          run_id: runId,
          request_id: requestId,
          provider: visibleBot.provider,
          prompt: text,
          model: visibleBot.model || undefined,
          location: visibleBot.locationOverride || undefined,
          instructions: visibleBot.instructions || undefined,
          client_message_id: requestId,
        });
        if (!ack.accepted) {
          const reason = ack.message || "Dedicated Bot computer rejected the turn.";
          useMobileBotThreadsStore
            .getState()
            .appendEvent(visibleBot.botId, runId, "failed", { error: reason });
          useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "needs_you", reason);
          setComposerError(reason);
        }
      } catch (reason) {
        const msg = errorText(reason);
        useMobileBotThreadsStore
          .getState()
          .appendEvent(visibleBot.botId, runId, "failed", { error: msg });
        useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "needs_you", msg);
        setComposerError(msg);
      }
    },
    [visibleBot, blockedMessage, viewerUserId],
  );

  const handleSubmit = useCallback(() => {
    const text = draft.trim();
    if (!text) return;
    setDraft("");
    void deliverPrompt(text);
  }, [draft, deliverPrompt]);

  const handleStop = useCallback(() => {
    if (!visibleBot || !visibleBot.deviceId || !activeRunId || !deviceOnline) return;
    void hostStopTurn(visibleBot.deviceId, {
      session: visibleBot.sessionId,
      run_id: activeRunId,
    })
      .then(() => {
        useMobileBotThreadsStore
          .getState()
          .appendEvent(visibleBot.botId, activeRunId, "canceled", {});
        useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "idle", "");
      })
      .catch((reason) => notify({ message: errorText(reason), tone: "error" }));
  }, [visibleBot, activeRunId, deviceOnline]);

  if (!visibleBot) {
    return (
      <StackPage className="flex min-h-0 flex-col">
        <MobilePageWrapper title="Bot">
          <EmptyState
            title="Bot unavailable"
            line="This Bot could not be found or is no longer accessible on this account."
          />
        </MobilePageWrapper>
      </StackPage>
    );
  }

  const canSend = !blockedMessage && !working && draft.trim().length > 0;

  return (
    <StackPage className="flex min-h-0 flex-col">
      <MobilePageWrapper
        title={visibleBot.name}
        end={
          <Badge tone={deviceOnline ? "green" : "amber"}>
            {deviceOnline ? "Online" : "Offline"}
          </Badge>
        }
      >
        <div className="flex min-h-0 flex-1 flex-col">
          <div className="flex items-center justify-between gap-2 border-b border-border/60 px-3 py-2">
            <div className="flex min-w-0 items-center gap-2">
              <Text bare tone="muted" className="flex shrink-0">
                <Bot aria-hidden />
              </Text>
              <Text size="meta" tone="muted">
                {hostName}, {visibleBot.provider}
              </Text>
            </div>
            {working ? (
              <Button variant="quiet" size="sm" icon={Square} onClick={handleStop}>
                Stop
              </Button>
            ) : null}
          </div>

          {blockedMessage ? (
            <div className="px-3 pt-2">
              <Surface
                tone="card"
                radius="lg"
                role="status"
                className="flex items-start gap-2 border border-tone-amber/30 px-3 py-2"
              >
                <ShieldAlert className="mt-0.5 text-tone-amber" aria-hidden />
                <Text size="meta" tone="muted" wrap>
                  {blockedMessage}
                </Text>
              </Surface>
            </div>
          ) : null}

          <BotDelegationList
            delegations={delegations}
            onAnswer={(delegation, requestId, decision) =>
              void answerDelegation(delegation, requestId, decision)
            }
            onCancel={(delegation) => void cancelDelegation(delegation)}
          />

          <div
            ref={transcriptRef}
            className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-3 py-3"
          >
            {adaptedRuns.length === 0 ? (
              <div className="grid h-full place-items-center px-4">
                <ChannelWelcome
                  mark={
                    <BotIcon
                      seed={visibleBot.botId}
                      variant={visibleBot.avatar ?? undefined}
                      className="h-10 w-10"
                    />
                  }
                  title={visibleBot.name}
                  line="This is the start of the conversation."
                />
              </div>
            ) : (
              <div className="flex flex-col gap-4">
                {adaptedRuns.map(({ entry, result, assistantText, live }) => (
                  <div key={entry.run.id} className="flex flex-col gap-3">
                    <Surface tone="card" radius="xl" className="flex flex-col gap-1 p-3">
                      <Text size="caption" weight="medium" tone="muted">
                        You
                      </Text>
                      <Text wrap size="body" className="whitespace-pre-wrap">
                        {entry.run.prompt}
                      </Text>
                    </Surface>
                    <div className="flex flex-col gap-1.5 px-1">
                      <div className="flex items-center gap-2">
                        <Text bare tone="muted" className="flex shrink-0">
                          <Bot aria-hidden />
                        </Text>
                        <Text size="control" weight="medium" tone="bright">
                          {visibleBot.name}
                        </Text>
                      </div>
                      <AgentTurnContent
                        items={result.turnItems as unknown as MobileTurnItem[]}
                        fallbackText={assistantText}
                        live={live}
                        canAnswer={deviceOnline}
                        stoppedBy={entry.status === "canceled" ? viewerUserId : null}
                        onAnswer={(requestId, decision) =>
                          answerApproval(entry.run.id, requestId, decision)
                        }
                      />
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          <ComposerDock aria-label="Bot message composer" className="px-2 pb-2">
            <MessageComposer
              variant="dock"
              validationMessage={composerError ?? undefined}
              inputProps={{
                value: draft,
                disabled: Boolean(blockedMessage),
                placeholder: blockedMessage
                  ? "Read-only while Bot computer is unavailable"
                  : `Message ${visibleBot.name}…`,
                onChange: (event) => {
                  setDraft(event.target.value);
                  if (composerError) setComposerError(null);
                },
                onKeyDown: (event) => {
                  if (event.key === "Enter" && !event.shiftKey && canSend) {
                    event.preventDefault();
                    handleSubmit();
                  }
                },
              }}
              end={
                <MessageComposerSend
                  label="Send"
                  disabled={!canSend}
                  busy={working}
                  onClick={handleSubmit}
                />
              }
            />
          </ComposerDock>
        </div>
      </MobilePageWrapper>
    </StackPage>
  );
}
