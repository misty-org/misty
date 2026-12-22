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
  type HostStreamHandle,
  type HostSubscribeInitial,
} from "@/features/account/devices/remote_control";
import {
  hostBotDelegationAnswer,
  hostBotDelegationCancel,
  hostBotStateGet,
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  hostStopTurn,
  hostSubscribe,
  type ApprovalDecisionValue,
  type HostDurableBotDelegation,
  type RequestAnswer,
} from "@/features/account/devices/host_transport";
import { botRunEvent, type BotThreadRun } from "@/features/sessions/bot_runs";
import { buildStructuredTranscript } from "@/features/agents/conversations/view/structured_transcript_adapter";
import { useBotsStore } from "@/features/sessions/bots_store";
import { useSessionRegistry } from "@/features/sessions/session_registry";
import { errorText } from "@/shared/lib/format";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";
import {
  AgentTurnContent,
  type MobileApprovalDecision,
  type MobileTurnItem,
} from "./AgentTurnCard";
import { useMobileBotThreadsStore } from "./mobile_bot_thread";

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
  const [delegations, setDelegations] = useState<HostDurableBotDelegation[]>([]);
  const transcriptRef = useRef<HTMLDivElement | null>(null);
  const streamRef = useRef<HostStreamHandle<HostSubscribeInitial> | null>(null);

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

  const syncBot = useCallback(async () => {
    if (!visibleBot) return;
    const saved = await hostBotStateGet(visibleBot.deviceId, visibleBot.botId).catch(() => null);
    if (!saved) return;
    setDelegations(saved.delegations ?? []);
    useMobileBotThreadsStore.getState().showScheduledRuns(visibleBot, saved.scheduled_runs ?? []);
  }, [visibleBot]);

  useEffect(() => {
    if (deviceOnline) void syncBot();
  }, [deviceOnline, syncBot]);

  useEffect(() => {
    if (!visibleBot || !deviceOnline) {
      streamRef.current?.close();
      streamRef.current = null;
      return;
    }

    let cancelled = false;
    const openStream = async () => {
      try {
        const handle = await hostSubscribe(visibleBot.deviceId, {
          onData: (ev) => {
            if (cancelled) return;
            if (ev.event === "runs.changed") {
              // A schedule may have started or finished this Bot.
              void syncBot();
              return;
            }
            const currentActiveId =
              useMobileBotThreadsStore.getState().threadsByBotId[visibleBot.botId]?.activeRunId ??
              undefined;
            if (!currentActiveId) return;
            const mapped = botRunEvent(ev, visibleBot.sessionId, currentActiveId, viewerUserId);
            if (!mapped) return;
            useMobileBotThreadsStore
              .getState()
              .appendEvent(visibleBot.botId, currentActiveId, mapped.kind, mapped.payload);

            if (mapped.kind === "approval_request") {
              useSessionRegistry
                .getState()
                .updateStatus(
                  visibleBot.sessionId,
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
              useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "working", "");
            } else if (mapped.kind === "completed" || mapped.kind === "canceled") {
              useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "idle", "");
            } else if (mapped.kind === "failed") {
              const err =
                typeof mapped.payload.error === "string"
                  ? mapped.payload.error
                  : "Remote Bot run failed.";
              useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "needs_you", err);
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
  }, [visibleBot, deviceOnline, viewerUserId, syncBot]);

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
      if (!visibleBot || !deviceOnline) return;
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
          device_id: visibleBot.deviceId,
          prompt: text,
          created_at: createdAt,
        },
        requestId,
      );
      useSessionRegistry.getState().updateStatus(visibleBot.sessionId, "working", "");

      try {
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

  const answerDelegation = useCallback(
    async (
      delegation: HostDurableBotDelegation,
      approvalRequestId: string,
      decision: ApprovalDecisionValue,
    ) => {
      if (!visibleBot || !deviceOnline) return;
      try {
        const res = await hostBotDelegationAnswer(visibleBot.deviceId, {
          delegation_id: delegation.delegation_id,
          request_id: approvalRequestId,
          decision,
        });
        await hostRemoteTurnAnswer(delegation.target_device_id, {
          session: delegation.target_session_id,
          request_id: approvalRequestId,
          answer: { kind: "approval", answer: { decision } },
        }).catch(() => undefined);
        if (res?.delegation) {
          setDelegations((prev) =>
            prev.map((d) =>
              d.delegation_id === res.delegation.delegation_id ? res.delegation : d,
            ),
          );
        }
      } catch (reason) {
        notify({ message: errorText(reason), tone: "error" });
      }
    },
    [visibleBot, deviceOnline],
  );

  const cancelDelegation = useCallback(
    async (delegation: HostDurableBotDelegation) => {
      if (!visibleBot || !deviceOnline) return;
      try {
        const res = await hostBotDelegationCancel(visibleBot.deviceId, delegation.delegation_id);
        await hostStopTurn(delegation.target_device_id, {
          session: delegation.target_session_id,
          run_id: delegation.run_id,
        }).catch(() => undefined);
        if (res?.delegation) {
          setDelegations((prev) =>
            prev.map((d) =>
              d.delegation_id === res.delegation.delegation_id ? res.delegation : d,
            ),
          );
        }
      } catch (reason) {
        notify({ message: errorText(reason), tone: "error" });
      }
    },
    [visibleBot, deviceOnline],
  );

  const handleStop = useCallback(() => {
    if (!visibleBot || !activeRunId || !deviceOnline) return;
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
              <Bot className="size-4 shrink-0 text-cream-muted" aria-hidden />
              <Text size="meta" tone="muted" className="truncate">
                {hostName} · {visibleBot.provider}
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
                <ShieldAlert className="mt-0.5 size-4 shrink-0 text-tone-amber" aria-hidden />
                <Text size="meta" tone="muted" wrap>
                  {blockedMessage}
                </Text>
              </Surface>
            </div>
          ) : null}

          {delegations.length > 0 ? (
            <div className="flex flex-col gap-2 border-b border-border/60 px-3 py-2">
              <Text size="caption" weight="medium" tone="muted">
                Delegated work ({delegations.length})
              </Text>
              {delegations.map((del) => {
                const pending = (del.pending_approvals ?? []).filter((a) => a.status === "pending");
                return (
                  <Surface
                    key={del.delegation_id}
                    tone="card"
                    radius="lg"
                    className="flex flex-col gap-1.5 border border-border/60 px-2.5 py-2"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <Text size="meta" weight="medium" className="truncate">
                        {del.target_workspace_name} · {del.target_device_name}
                      </Text>
                      <Badge
                        tone={
                          del.status === "completed"
                            ? "green"
                            : del.status === "needs_input" || del.status === "offline_blocked"
                              ? "amber"
                              : undefined
                        }
                      >
                        {del.status}
                      </Badge>
                    </div>
                    {del.output ? (
                      <Text size="caption" tone="muted" wrap>
                        {del.output}
                      </Text>
                    ) : null}
                    {del.error ? (
                      <Text size="caption" tone="danger" wrap>
                        {del.error}
                      </Text>
                    ) : null}
                    {pending.map((apr) => (
                      <div key={apr.request_id} className="flex flex-col gap-1 pt-1">
                        <Text size="caption" wrap>
                          {apr.summary}
                        </Text>
                        <div className="flex items-center justify-end gap-1.5">
                          <Button
                            size="sm"
                            variant="secondary"
                            onClick={() => void answerDelegation(del, apr.request_id, "deny")}
                          >
                            Deny
                          </Button>
                          <Button
                            size="sm"
                            variant="primary"
                            onClick={() => void answerDelegation(del, apr.request_id, "allow_once")}
                          >
                            Allow
                          </Button>
                        </div>
                      </div>
                    ))}
                    {del.status === "running" || del.status === "accepted" ? (
                      <div className="flex justify-end">
                        <Button
                          size="sm"
                          variant="quiet"
                          onClick={() => void cancelDelegation(del)}
                        >
                          Stop child
                        </Button>
                      </div>
                    ) : null}
                  </Surface>
                );
              })}
            </div>
          ) : null}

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
                        <Bot className="size-4 shrink-0 text-cream-muted" aria-hidden />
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
