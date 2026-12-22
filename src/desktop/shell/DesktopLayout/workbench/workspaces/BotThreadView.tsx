import {
  Activity,
  Bot,
  CalendarClock,
  Check,
  ChevronDown,
  ChevronRight,
  FolderOpen,
  Monitor,
  Pencil,
  Plus,
  RefreshCw,
  ScrollText,
  Shield,
  ShieldAlert,
  Square,
  Wrench,
  X,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  ActivityPanel,
  ActivityRow,
  ActivitySection,
  Badge,
  BotIcon,
  Button,
  ChannelHeader,
  ChannelWelcome,
  ComposerDock,
  composerScrollClass,
  devicePlatform,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  IconButton,
  Input,
  MenuItem,
  Text,
  notify,
  type ActionBarItem,
} from "@misty/ui";
import {
  AgentWorkspaceFrame,
  DraftDictation,
  MistyComposer,
  chatToolInfo,
  sidePanelShown,
  useSidePanel,
} from "@/features/agents";
import { useWorkComposerControls } from "./use_work_composer_controls";
import type {
  GlobalAiConversation,
  GlobalAiMessage,
} from "@/features/agents/conversations/state/conversation_types";
import { AgentTypingLine } from "@/features/agents/conversations/view/AgentTypingLine";
import { AgentConversationTranscript } from "@/features/agents/conversations/view/AgentConversationTranscript";
import { buildStructuredTranscript } from "@/features/agents/conversations/view/structured_transcript_adapter";
import { TurnAnswersContext, type TurnAnswers } from "@/features/agents/turns/turn_answers";
import type { ApprovalDecision } from "@/features/agents/turns/turn_item_types";
import { baseTurnItems, seedTurnItems } from "@/features/agents/turns/turn_items_store";
import {
  computerDevicesOf,
  useHostsStore,
  type HostStreamHandle,
  type HostSubscribeInitial,
} from "@/features/account/devices/remote_control";
import {
  checkDeviceRunnable,
  compatibleComputers,
  toUnifiedDevice,
} from "@/features/account/devices/device_compatibility";
import {
  hostEnvironmentGet,
  hostProvidersProbe,
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  hostStopTurn,
  hostSubscribe,
  type RequestAnswer,
} from "@/features/account/devices/host_transport";
import { botRunEvent, type BotThreadRun } from "@/features/sessions/bot_runs";
import type { HostEnvironmentSummary, HostProviderStatus } from "@/features/environment";
import { useBotsStore, useSessionRegistry, type BotRecord } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { errorText } from "@/shared/lib/format";
import type { AgentProfile } from "@/shared/schemas";
import { BotEditorDialog } from "../BotEditorDialog";
import { useCurrentDeviceId } from "../bot_registry";
import { BotMentionsPanel } from "./BotMentionsPanel";
import {
  discoverBotCatalog,
  useBotControllerStore,
  type BotDelegationRecord,
  type BotDelegationStatus,
} from "./bot_controller";

interface HydratedTurn {
  sessionId: string;
  turnSeq: number;
  userPrompt: string;
  assistantReply: string;
  createdAt: number;
}

interface HydratedContext {
  sessionId: string;
  tailTurns?: HydratedTurn[];
}

const EMPTY_RUNS: BotThreadRun[] = [];

function makeId(prefix: string): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `${prefix}_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}

function delegationTone(status: BotDelegationStatus): "green" | "amber" | "red" | undefined {
  switch (status) {
    case "completed":
      return "green";
    case "running":
    case "accepted":
      return "amber";
    case "needs_input":
    case "failed":
    case "offline_blocked":
      return "red";
    default:
      return undefined;
  }
}

function delegationLabel(status: BotDelegationStatus): string {
  switch (status) {
    case "accepted":
      return "Accepted";
    case "running":
      return "Running";
    case "needs_input":
      return "Needs input";
    case "completed":
      return "Completed";
    case "failed":
      return "Failed";
    case "canceled":
      return "Canceled";
    case "offline_blocked":
      return "Offline";
  }
}

export function BotThreadView({ botId }: { botId: string }) {
  const bot = useBotsStore((state) => state.botsById[botId]);
  const upsertBot = useBotsStore((state) => state.upsertBot);
  const deleteBot = useBotsStore((state) => state.deleteBot);
  const session = useSessionRegistry((state) =>
    bot ? state.sessionsById[bot.sessionId] : undefined,
  );
  const allSessions = useSessionRegistry((state) => state.sessionsById);
  const hosts = useHostsStore((state) => state.devices);
  const loadHosts = useHostsStore((state) => state.load);

  const threadState = useBotControllerStore((state) => state.threadsByBotId[botId]);
  const delegationsById = useBotControllerStore((state) => state.delegationsById);
  const schedulesById = useBotControllerStore((state) => state.schedulesById);

  const runs = threadState?.runs ?? EMPTY_RUNS;
  const activeRunId = threadState?.activeRunId ?? null;

  const delegations = useMemo(
    () =>
      Object.values(delegationsById)
        .filter((d) => d.botId === botId)
        .sort((a, b) => b.createdAt - a.createdAt),
    [botId, delegationsById],
  );

  const schedules = useMemo(
    () =>
      Object.values(schedulesById)
        .filter((s) => s.botId === botId)
        .sort((a, b) => b.createdAt - a.createdAt),
    [botId, schedulesById],
  );

  const [draft, setDraft] = useState("");
  const [composerError, setComposerError] = useState<string | null>(null);
  const overviewOpen = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  const [editing, setEditing] = useState(false);
  const [probing, setProbing] = useState(false);
  const [envSummary, setEnvSummary] = useState<HostEnvironmentSummary | null>(null);
  const [providerStatus, setProviderStatus] = useState<HostProviderStatus | null>(null);
  const [expandedDelegations, setExpandedDelegations] = useState<Record<string, boolean>>({});
  const [addingSchedule, setAddingSchedule] = useState(false);
  const [scheduleName, setScheduleName] = useState("");
  const [scheduleCron, setScheduleCron] = useState("0 9 * * *");
  const [schedulePrompt, setSchedulePrompt] = useState("");
  const [addingDelegation, setAddingDelegation] = useState(false);
  const [delegationPrompt, setDelegationPrompt] = useState("");
  const [delegationTargetKey, setDelegationTargetKey] = useState("");
  const [dispatchingDelegation, setDispatchingDelegation] = useState(false);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const transcriptRef = useRef<HTMLDivElement | null>(null);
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
      await invoke("context_record_turn", {
        account: targetBot.account,
        commandId: `bot_turn_${targetBot.sessionId}_${completedRun.requestId}`,
        turn: {
          sessionId: targetBot.sessionId,
          turnSeq,
          userPrompt: completedRun.run.prompt,
          assistantReply,
          toolSummaries: [],
          touchedFiles: [],
          diffStat: "",
          attachmentRefs: [],
          taskRefs: [],
          inputTokens: 0,
          outputTokens: 0,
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
        const hydrated = await invoke<HydratedContext>("context_hydrate", {
          sessionId: bot.sessionId,
          maxChars: 120_000,
        });
        if (!active || !Array.isArray(hydrated?.tailTurns) || hydrated.tailTurns.length === 0) {
          return;
        }
        const seeded: BotThreadRun[] = hydrated.tailTurns.map((turn) => {
          const runId = `hist_${bot.sessionId}_${turn.turnSeq}`;
          const iso = new Date(turn.createdAt || Date.now()).toISOString();
          return {
            run: {
              id: runId,
              request_id: `hist_req_${turn.turnSeq}`,
              owner_user_id: bot.account || "local",
              actor_kind: "human",
              session_id: bot.sessionId,
              device_id: bot.deviceId,
              prompt: turn.userPrompt,
              created_at: iso,
            },
            requestId: `hist_req_${turn.turnSeq}`,
            events: [
              { run_id: runId, seq: 1, kind: "accepted", timestamp: iso, payload: {} },
              {
                run_id: runId,
                seq: 2,
                kind: "completed",
                timestamp: iso,
                payload: { text: turn.assistantReply },
              },
            ],
            nextSeq: 3,
            status: "completed",
            persistedTurnSeq: turn.turnSeq,
          };
        });
        useBotControllerStore.getState().seedBotRuns(bot.botId, seeded);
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
                const built = buildStructuredTranscript({
                  sessionId: bot.sessionId,
                  title: bot.name,
                  viewerUserId: bot.account || "local",
                  run: latestRun.run,
                  events: latestRun.events,
                  defaultAssistant: {
                    id: bot.botId,
                    name: bot.name,
                    role: "bot",
                    engine: bot.provider,
                  },
                });
                const reply =
                  built.conversation.messages.find((m) => m.role === "assistant")?.content ?? "";
                void persistCompletedTurn(bot, latestRun, reply);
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

  const viewerUserId = bot?.account || "local";

  const agentProfile = useMemo<AgentProfile>(
    () =>
      ({
        id: bot?.botId ?? botId,
        name: bot?.name ?? "Bot",
        engine: bot?.provider ?? "claude",
      }) as AgentProfile,
    [bot?.botId, bot?.name, bot?.provider, botId],
  );

  // Build normalized structured transcript across all runs in this Bot's continuous thread via D03.
  const adapted = useMemo(() => {
    if (!bot) {
      return { perRun: [], conversation: undefined };
    }
    const perRun = runs.map((entry) => ({
      entry,
      result: buildStructuredTranscript({
        sessionId: bot.sessionId,
        title: bot.name,
        viewerUserId,
        promptAuthor: {
          id: viewerUserId,
          name: "You",
          role: "human",
        },
        run: entry.run,
        events: entry.events,
        defaultAssistant: {
          id: bot.botId,
          name: bot.name,
          role: "bot",
          engine: bot.provider,
        },
      }),
    }));

    const messages: GlobalAiMessage[] = [];
    for (const item of perRun) {
      messages.push(...item.result.conversation.messages);
    }

    const firstCreated = perRun[0]?.result.conversation.createdAt ?? new Date(0).toISOString();
    const lastUpdated = perRun[perRun.length - 1]?.result.conversation.updatedAt ?? firstCreated;

    const conversation: GlobalAiConversation | undefined = messages.length
      ? {
          id: bot.sessionId,
          agentId: bot.botId,
          title: bot.name,
          createdAt: firstCreated,
          updatedAt: lastUpdated,
          messages,
          remote: true,
        }
      : undefined;

    return { perRun, conversation };
  }, [bot, runs, viewerUserId]);

  // Keep useTurnItemsStore synchronized so AgentConversationTranscript renders tool calls,
  // diffs, reasoning, Markdown, and inline approval cards cleanly.
  useEffect(() => {
    for (const { entry, result } of adapted.perRun) {
      if (!result.turnItems.length) continue;
      if (
        entry.status === "accepted" ||
        entry.status === "streaming" ||
        entry.status === "needs_input"
      ) {
        baseTurnItems(entry.run.id, result.turnItems);
      } else {
        seedTurnItems(entry.run.id, result.turnItems);
      }
    }
  }, [adapted.perRun]);

  useLayoutEffect(() => {
    if (transcriptRef.current) {
      transcriptRef.current.scrollTop = transcriptRef.current.scrollHeight;
    }
  }, [adapted.conversation?.messages.length, activeRunId]);

  const catalog = useMemo(() => {
    if (!bot) return null;
    return discoverBotCatalog({
      account: bot.account,
      botId: bot.botId,
      hosts,
      sessions: Object.values(allSessions),
    });
  }, [allSessions, bot, hosts]);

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

  const working = Boolean(activeRunId);

  const providerBlocked = Boolean(
    providerStatus &&
    (!providerStatus.installed ||
      providerStatus.authState === "signed_out" ||
      providerStatus.authState === "expired"),
  );

  const blockedMessage = !bot
    ? null
    : !deviceOnline
      ? `Dedicated Bot computer "${bot.deviceName || bot.deviceId}" is offline (read-only). Misty will not silently fall back to another device.`
      : providerBlocked
        ? providerStatus?.setupHint ||
          `Sign in to "${bot.provider}" locally on "${bot.deviceName || bot.deviceId}".`
        : null;

  const deliverPrompt = useCallback(
    async (promptText: string) => {
      if (!bot) return;
      const text = promptText.trim();
      if (!text || working || blockedMessage) return;

      const runId = makeId("brun");
      const requestId = makeId("req");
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
          location: bot.locationOverride || envSummary?.root || undefined,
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
    [blockedMessage, bot, envSummary?.root, viewerUserId, working],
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

  if (!bot) {
    return (
      <EmptyState
        icon={Bot}
        title="Bot unavailable"
        line="Create a Bot in the Bots section of the Work sidebar to start a persistent conversation."
      />
    );
  }

  function submitDraft() {
    const trimmed = draft.trim();
    if (!trimmed || working || blockedMessage) return;
    setDraft("");
    void deliverPrompt(trimmed);
  }

  function onSchedule(work: Promise<void>) {
    void work.catch((err: unknown) => notify({ tone: "error", message: errorText(err) }));
  }

  async function handleCreateSchedule() {
    if (!bot) return;
    if (!scheduleName.trim() || !schedulePrompt.trim() || !scheduleCron.trim()) {
      notify({ tone: "error", message: "Enter a name, cron schedule, and prompt." });
      return;
    }
    try {
      await useBotControllerStore.getState().saveSchedule(bot, {
        name: scheduleName,
        prompt: schedulePrompt,
        cron: scheduleCron,
        timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
        retryLimit: 1,
        missedRunPolicy: "run_once",
        enabled: true,
      });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
      return;
    }
    setScheduleName("");
    setSchedulePrompt("");
    setScheduleCron("0 9 * * *");
    setAddingSchedule(false);
  }

  async function handleDispatchDelegation() {
    if (!bot || !catalog) return;
    const promptText = delegationPrompt.trim();
    const targetWs =
      catalog.workspaces.find(
        (ws) => `${ws.deviceId}::${ws.workspaceId}` === delegationTargetKey,
      ) ?? catalog.workspaces[0];
    if (!targetWs || !promptText) {
      notify({ tone: "error", message: "Choose a workspace and enter a delegation prompt." });
      return;
    }
    setDispatchingDelegation(true);
    try {
      const parentRequestId = makeId("parent");
      const childRequestId = makeId("child");
      await useBotControllerStore.getState().dispatchDelegation({
        botId: bot.botId,
        botHostDeviceId: bot.deviceId,
        parentRequestId,
        childRequestId,
        targetDeviceId: targetWs.deviceId,
        targetDeviceName: targetWs.deviceName,
        targetWorkspaceId: targetWs.workspaceId,
        targetWorkspaceName: targetWs.name,
        targetSessionId: `sess_${targetWs.workspaceId}_${childRequestId}`,
        provider: bot.provider,
        model: bot.model || undefined,
        location: targetWs.folder,
        prompt: promptText,
      });
      setDelegationPrompt("");
      setAddingDelegation(false);
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setDispatchingDelegation(false);
    }
  }

  const effectiveLocation = bot.locationOverride || envSummary?.root || "Not set";
  const localDevice = useMemo(
    () => ({
      platform: devicePlatform(typeof navigator === "undefined" ? "" : navigator.userAgent),
      label: bot.deviceName || bot.deviceId || "Remote",
    }),
    [bot.deviceId, bot.deviceName],
  );
  const { items: composerItems, deviceControl } = useWorkComposerControls({
    account: bot.account,
    scope: `bot:${bot.botId}`,
    conversationId: bot.sessionId,
    engine: bot.provider || undefined,
    localDevice,
    disabled: Boolean(blockedMessage) || working,
  });

  const statusLabel =
    session?.status === "needs_you"
      ? "Needs you"
      : session?.status === "working" || working
        ? "Working"
        : "Idle";

  const cliStatus = !deviceOnline
    ? "Offline"
    : !providerStatus
      ? "Not checked"
      : !providerStatus.installed
        ? "Not installed"
        : providerStatus.authState;

  const headerActions = useMemo<ActionBarItem[]>(() => {
    const actions: ActionBarItem[] = [
      {
        id: "edit-bot",
        label: "Edit",
        icon: Pencil,
        priority: 2,
        onSelect: () => setEditing(true),
      },
      {
        id: "activity",
        label: chatToolInfo.activity.name,
        icon: chatToolInfo.activity.icon,
        priority: 4,
        pressed: overviewOpen,
        onSelect: () => useSidePanel.getState().toggleActivity(),
      },
    ];
    if (!sideShown || overviewOpen) {
      actions.push({
        id: "tools",
        label: "Toolkit",
        icon: Wrench,
        priority: 3,
        pressed: false,
        onSelect: () => useSidePanel.getState().togglePanel(),
      });
    }
    return actions;
  }, [overviewOpen, sideShown]);

  const header = (
    <ChannelHeader
      leading={
        <BotIcon
          state={
            session?.status === "needs_you"
              ? "needs_you"
              : session?.status === "working" || working
                ? "working"
                : "idle"
          }
          seed={bot.botId}
          variant={bot.avatar ?? undefined}
          className="h-6 w-6"
        />
      }
      name={bot.name}
      topic={blockedMessage ? `${bot.deviceName || bot.deviceId} · Offline` : undefined}
      actionsLabel="Bot tools"
      actions={headerActions}
    />
  );

  const activityContent = (
    <ActivityPanel label="Bot details">
      <ActivitySection
        title="Bot"
        subject={statusLabel}
        end={
          <IconButton
            size="sm"
            label="Re-check"
            disabled={probing}
            onClick={() => void refreshHostState(true)}
          >
            <RefreshCw />
          </IconButton>
        }
      >
        <ActivityRow
          icon={Monitor}
          label="Device"
          value={`${bot.deviceName || bot.deviceId} (${deviceOnline ? "online" : "offline"})`}
        />
        {effectiveLocation !== "Not set" ? (
          <ActivityRow icon={FolderOpen} label="Location" value={effectiveLocation} />
        ) : null}
        <ActivityRow
          icon={Shield}
          label="Sandbox"
          value={`${envSummary?.sandboxProfile || "default"} · ${envSummary?.approvalPolicy || "supervised"}`}
        />
        <ActivityRow icon={Bot} label="Provider" value={bot.provider} />
        <ActivityRow icon={Activity} label="Status" value={cliStatus} />
        {bot.instructions ? (
          <ActivityRow icon={ScrollText} label="Instructions" onOpen={() => setEditing(true)} />
        ) : null}
      </ActivitySection>

      <ActivitySection
        title="Delegations"
        subject={delegations.length > 0 ? String(delegations.length) : undefined}
        end={
          catalog && catalog.workspaces.length > 0 ? (
            <IconButton size="sm" label="Delegate" onClick={() => setAddingDelegation((v) => !v)}>
              <Plus />
            </IconButton>
          ) : undefined
        }
      >
        {addingDelegation && catalog && catalog.workspaces.length > 0 ? (
          <div className="mb-2 flex flex-col gap-2 rounded-lg border border-charcoal-border p-2.5">
            <select
              aria-label="Target workspace"
              className="h-8 rounded-md border border-charcoal-border bg-transparent px-2 text-xs"
              value={
                delegationTargetKey ||
                `${catalog.workspaces[0]!.deviceId}::${catalog.workspaces[0]!.workspaceId}`
              }
              onChange={(e) => setDelegationTargetKey(e.target.value)}
            >
              {catalog.workspaces.map((ws) => (
                <option
                  key={`${ws.deviceId}::${ws.workspaceId}`}
                  value={`${ws.deviceId}::${ws.workspaceId}`}
                >
                  {ws.label}
                </option>
              ))}
            </select>
            <Input
              placeholder="Task prompt for workspace worker"
              value={delegationPrompt}
              onChange={(e) => setDelegationPrompt(e.target.value)}
            />
            <div className="flex items-center justify-end gap-1.5">
              <Button size="sm" variant="secondary" onClick={() => setAddingDelegation(false)}>
                Cancel
              </Button>
              <Button
                size="sm"
                variant="primary"
                disabled={dispatchingDelegation}
                onClick={() => void handleDispatchDelegation()}
              >
                {dispatchingDelegation ? "Dispatching…" : "Dispatch"}
              </Button>
            </div>
          </div>
        ) : null}
        {delegations.length === 0 ? (
          <Text size="meta" tone="muted" className="px-1 py-1">
            No cross-device delegations yet.
          </Text>
        ) : (
          <div className="flex flex-col gap-1.5">
            {delegations.map((del) => (
              <DelegationCard
                key={del.delegationId}
                delegation={del}
                expanded={Boolean(expandedDelegations[del.delegationId])}
                onToggle={() =>
                  setExpandedDelegations((prev) => ({
                    ...prev,
                    [del.delegationId]: !prev[del.delegationId],
                  }))
                }
              />
            ))}
          </div>
        )}
      </ActivitySection>

      <ActivitySection
        title="Schedules"
        subject={schedules.length > 0 ? String(schedules.length) : undefined}
        end={
          <div className="flex items-center gap-1">
            <IconButton size="sm" label="Add" onClick={() => setAddingSchedule((v) => !v)}>
              <Plus />
            </IconButton>
          </div>
        }
      >
        {addingSchedule ? (
          <div className="mb-2 flex flex-col gap-2 rounded-lg border border-charcoal-border p-2.5">
            <Input
              placeholder="Schedule name"
              value={scheduleName}
              onChange={(e) => setScheduleName(e.target.value)}
            />
            <Input
              placeholder="Cron (e.g. 0 9 * * *)"
              value={scheduleCron}
              onChange={(e) => setScheduleCron(e.target.value)}
            />
            <Input
              placeholder="Prompt to run"
              value={schedulePrompt}
              onChange={(e) => setSchedulePrompt(e.target.value)}
            />
            <div className="flex items-center justify-end gap-1.5">
              <Button size="sm" variant="secondary" onClick={() => setAddingSchedule(false)}>
                Cancel
              </Button>
              <Button size="sm" variant="primary" onClick={() => void handleCreateSchedule()}>
                Save
              </Button>
            </div>
          </div>
        ) : null}
        {schedules.length === 0 ? (
          <Text size="meta" tone="muted" className="px-1 py-1">
            No recurring schedules yet.
          </Text>
        ) : (
          schedules.map((sched) => (
            <ActivityRow
              key={sched.id}
              icon={CalendarClock}
              label={sched.name}
              value={
                sched.lastOutcome === "failed"
                  ? `Last run failed: ${sched.lastError ?? "unknown reason"}`
                  : sched.cron
              }
              end={
                <div className="flex items-center gap-1">
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={!deviceOnline || working}
                    onClick={() =>
                      onSchedule(useBotControllerStore.getState().runScheduleNow(sched.id))
                    }
                  >
                    Run now
                  </Button>
                  <Button
                    size="sm"
                    variant={sched.enabled ? "secondary" : "quiet"}
                    disabled={!deviceOnline}
                    onClick={() =>
                      onSchedule(
                        useBotControllerStore
                          .getState()
                          .setScheduleEnabled(sched.id, !sched.enabled),
                      )
                    }
                  >
                    {sched.enabled ? "Enabled" : "Paused"}
                  </Button>
                  <IconButton
                    size="sm"
                    label="Delete schedule"
                    disabled={!deviceOnline}
                    onClick={() =>
                      onSchedule(useBotControllerStore.getState().deleteSchedule(sched.id))
                    }
                  >
                    <Trash2 />
                  </IconButton>
                </div>
              }
            />
          ))
        )}
      </ActivitySection>

      <BotMentionsPanel botId={bot.botId} />
    </ActivityPanel>
  );

  return (
    <>
      <AgentWorkspaceFrame
        agent={agentProfile}
        messages={adapted.conversation?.messages}
        conversationId={bot.sessionId}
        channelId={bot.sessionId}
        channelName={bot.name}
        header={header}
        activityContent={activityContent}
        tools
      >
        <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]">
          {blockedMessage ? (
            <div
              role="status"
              data-testid="bot-blocked-banner"
              className="flex shrink-0 items-center justify-between gap-2 border-b border-charcoal-border bg-[var(--color-surface-subtle)] px-4 py-1.5"
            >
              <div className="flex min-w-0 items-center gap-2">
                <ShieldAlert className="h-3.5 w-3.5 shrink-0 text-tone-amber" />
                <Text size="caption" tone="muted" wrap>
                  {blockedMessage}
                </Text>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                {swapCandidates.length > 0 ? (
                  <DropdownMenu modal={false}>
                    <DropdownMenuTrigger asChild>
                      <Button size="sm" variant="secondary" icon={Monitor}>
                        Swap device
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" width="sm" data-misty-layer-portal>
                      {swapCandidates.map((candidate) => (
                        <MenuItem
                          key={candidate.id}
                          icon={Monitor}
                          label={
                            candidate.isCurrent ? `${candidate.name} (This device)` : candidate.name
                          }
                          onSelect={() => {
                            void upsertBot({
                              ...bot,
                              deviceId: candidate.id,
                              deviceName: candidate.name,
                            })
                              .then(() =>
                                notify({
                                  message: `Moved ${bot.name} to ${candidate.name}. Context preserved.`,
                                }),
                              )
                              .catch((err: unknown) =>
                                notify({ tone: "error", message: errorText(err) }),
                              );
                          }}
                        />
                      ))}
                    </DropdownMenuContent>
                  </DropdownMenu>
                ) : null}
                <Button
                  size="sm"
                  variant="quiet"
                  icon={RefreshCw}
                  disabled={probing}
                  onClick={() => void refreshHostState(true)}
                >
                  {probing ? "Checking…" : "Re-check"}
                </Button>
              </div>
            </div>
          ) : null}

          <div
            ref={transcriptRef}
            data-slot="bot-conversation-stream"
            className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
          >
            <div className="flex w-full flex-1 flex-col gap-4">
              <TurnAnswersContext.Provider value={turnAnswers}>
                <AgentConversationTranscript
                  showCreate={false}
                  onCreate={() => {}}
                  onRunPlan={(planPrompt) => void deliverPrompt(planPrompt)}
                  onKeepPlanning={() => {}}
                  emptyContent={
                    <div className="px-4">
                      <ChannelWelcome
                        mark={
                          <BotIcon
                            state={
                              session?.status === "needs_you"
                                ? "needs_you"
                                : session?.status === "working" || working
                                  ? "working"
                                  : "idle"
                            }
                            seed={bot.botId}
                            variant={bot.avatar ?? undefined}
                            className="h-10 w-10"
                          />
                        }
                        title={bot.name}
                        line={bot.instructions || "This is the start of the conversation."}
                      />
                    </div>
                  }
                  view={{
                    personal: true,
                    conversation: adapted.conversation,
                    agent: agentProfile,
                    working,
                    onRetry: (retryPrompt) => void deliverPrompt(retryPrompt),
                  }}
                />
              </TurnAnswersContext.Provider>
            </div>
          </div>

          <ComposerDock>
            <AgentTypingLine
              conversation={adapted.conversation}
              agent={agentProfile}
              working={working}
            />
            <MistyComposer
              value={draft}
              onChange={setDraft}
              textareaRef={textareaRef}
              onSubmit={submitDraft}
              disabled={Boolean(blockedMessage)}
              busy={working}
              validationMessage={composerError ?? undefined}
              items={composerItems}
              end={
                <>
                  {deviceControl}
                  {working ? (
                    <IconButton label="Stop run" onClick={() => void handleStop()}>
                      <Square />
                    </IconButton>
                  ) : null}
                  <DraftDictation
                    textarea={textareaRef}
                    setDraft={setDraft}
                    reportError={(message) => setComposerError(message)}
                  />
                </>
              }
              placeholder={
                blockedMessage
                  ? "Execution blocked until dedicated computer/CLI is ready (read-only)."
                  : `Message ${bot.name}…`
              }
            />
          </ComposerDock>
        </div>
      </AgentWorkspaceFrame>

      <BotEditorDialog
        open={editing}
        account={bot.account}
        existing={bot}
        onSave={async (input) => {
          await upsertBot(input);
        }}
        onDelete={async (id) => {
          await deleteBot(id);
        }}
        onClose={() => setEditing(false)}
      />
    </>
  );
}

function DelegationCard({
  delegation,
  expanded,
  onToggle,
}: {
  delegation: BotDelegationRecord;
  expanded: boolean;
  onToggle: () => void;
}) {
  const pendingApprovals = delegation.pendingApprovals.filter((a) => a.status === "pending");
  const isActive =
    delegation.status === "accepted" ||
    delegation.status === "running" ||
    delegation.status === "needs_input";

  return (
    <div
      data-testid={`delegation-card-${delegation.delegationId}`}
      className="flex flex-col gap-2 rounded-lg border border-charcoal-border p-2.5"
    >
      <button
        type="button"
        onClick={onToggle}
        className="flex w-full items-center justify-between gap-2 text-left"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          {expanded ? (
            <ChevronDown className="size-3.5 shrink-0 text-ink-muted" />
          ) : (
            <ChevronRight className="size-3.5 shrink-0 text-ink-muted" />
          )}
          <div className="min-w-0">
            <Text size="meta" weight="medium" className="truncate">
              {delegation.targetWorkspaceName}
            </Text>
            <Text size="caption" tone="muted" className="truncate">
              {delegation.targetDeviceName}
            </Text>
          </div>
        </div>
        <Badge tone={delegationTone(delegation.status)}>{delegationLabel(delegation.status)}</Badge>
      </button>

      {pendingApprovals.map((approval) => (
        <div
          key={approval.requestId}
          className="flex flex-col gap-1.5 rounded-md border border-charcoal-border bg-[var(--color-surface-subtle)] p-2"
        >
          <Text size="caption" wrap>
            {approval.summary}
          </Text>
          <div className="flex items-center justify-end gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              icon={X}
              onClick={() =>
                void useBotControllerStore
                  .getState()
                  .answerDelegationApproval(delegation.delegationId, approval.requestId, "deny")
              }
            >
              Deny
            </Button>
            <Button
              size="sm"
              variant="primary"
              icon={Check}
              onClick={() =>
                void useBotControllerStore
                  .getState()
                  .answerDelegationApproval(
                    delegation.delegationId,
                    approval.requestId,
                    "allow_once",
                  )
              }
            >
              Allow
            </Button>
          </div>
        </div>
      ))}

      {expanded ? (
        <div className="flex flex-col gap-1.5 border-t border-charcoal-border pt-2">
          {delegation.output ? (
            <Text size="caption" wrap>
              {delegation.output}
            </Text>
          ) : null}
          {delegation.error ? (
            <Text size="caption" tone="danger" wrap>
              {delegation.error}
            </Text>
          ) : null}
          {isActive ? (
            <div className="flex justify-end">
              <Button
                size="sm"
                variant="secondary"
                icon={Square}
                onClick={() =>
                  void useBotControllerStore.getState().cancelDelegation(delegation.delegationId)
                }
              >
                Cancel child
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

export type { BotRecord };
