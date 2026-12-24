import { Bot, Pencil, Square, Wrench } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  BotIcon,
  Button,
  ChannelHeader,
  ChannelWelcome,
  ComposerDock,
  composerScrollClass,
  devicePlatform,
  EmptyState,
  IconButton,
  type ActionBarItem,
} from "@misty/ui";
import {
  DraftDictation,
  MistyComposer,
  chatToolInfo,
  sidePanelShown,
  useSidePanel,
} from "@/features/agents";
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import {
  AgentTypingLine,
  AgentConversationTranscript,
  TurnAnswersContext,
  baseTurnItems,
  seedTurnItems,
} from "@/features/agents/transcript";
import type { BotApprovalQuestion, BotJobRecord } from "@misty/work/bots/bot_job_types";
import type { BotThreadRun } from "@misty/work/bots/bot_runs";
import type { QueuedMessage } from "@misty/work/host/queued_messages";
import { useBotsStore, useSessionRegistry } from "@/features/sessions";
import type { AgentProfile } from "@/shared/schemas";
import { BotEditorDialog } from "@/desktop/shell/DesktopLayout/workbench/BotEditorDialog";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import {
  dispatchBotBranchPush,
  dispatchBotDraftPr,
  type BotCodeReviewData,
} from "./bot_code_review";
import { BotApprovalBanner } from "./BotApprovalBanner";
import { BotDetails } from "./BotDetails";
import { BotJobReportCard } from "./BotJobReportCard";
import { BotQueueBanner } from "./BotQueueBanner";
import { useBotControllerStore } from "./bot_controller";
import { useBotHost } from "./use_bot_host";
import { useBotTurns } from "./use_bot_turns";
import { buildBotThread } from "./bot_thread_transcript";
import { useWorkComposerControls } from "./WorkComposerControls";

const EMPTY_RUNS: BotThreadRun[] = [];
const EMPTY_JOBS: BotJobRecord[] = [];
const EMPTY_QUESTIONS: BotApprovalQuestion[] = [];
const EMPTY_WAITING: QueuedMessage[] = [];

export function BotThreadView({ botId }: { botId: string }) {
  const bot = useBotsStore((state) => state.botsById[botId]);
  const upsertBot = useBotsStore((state) => state.upsertBot);
  const deleteBot = useBotControllerStore((state) => state.deleteBot);
  const session = useSessionRegistry((state) =>
    bot ? state.sessionsById[bot.sessionId] : undefined,
  );
  const threadState = useBotControllerStore((state) => state.threadsByBotId[botId]);
  const jobs = useBotControllerStore((state) => state.jobsByBotId[botId]) ?? EMPTY_JOBS;
  const questions =
    useBotControllerStore((state) => state.questionsByBotId[botId]) ?? EMPTY_QUESTIONS;
  const waitingQueue =
    useBotControllerStore((state) => state.waitingQueueByBotId[botId]) ?? EMPTY_WAITING;
  const reconnecting = useBotControllerStore((state) => state.reconnectingByBotId[botId] ?? null);
  const currentDeviceId = useCurrentDeviceId();

  const runs = threadState?.runs ?? EMPTY_RUNS;
  const activeRunId = threadState?.activeRunId ?? null;

  const [draft, setDraft] = useState("");
  const overviewOpen = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  const [editing, setEditing] = useState(false);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const transcriptRef = useRef<HTMLDivElement | null>(null);

  const localDevice = useMemo(
    () => ({
      platform: devicePlatform(typeof navigator === "undefined" ? "" : navigator.userAgent),
      label: bot?.deviceName || "This computer",
    }),
    [bot?.deviceName],
  );

  const {
    items: composerItems,
    deviceControl,
    deviceReadiness,
  } = useWorkComposerControls({
    account: bot?.account ?? "",
    scope: `bot:${botId}`,
    conversationId: bot?.sessionId ?? "",
    engine: bot?.provider || undefined,
    localDevice,
    defaultDeviceId: bot?.default_device_id ?? null,
    needsBrowser: Boolean(bot?.card?.open_web_enabled || bot?.card?.sites.length),
    needsCommandLock: Boolean(bot?.card?.command_line_enabled),
    requiredSiteOrigins: bot?.card?.sites.map((s) => s.origin),
    disabled: false,
  });

  const host = useBotHost(bot, deviceReadiness.selectedDeviceId);
  const { deviceOnline, envSummary, targetDeviceId, targetDeviceName } = host;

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

  const adapted = useMemo(
    () => (bot ? buildBotThread(bot, runs, viewerUserId) : { perRun: [], conversation: undefined }),
    [bot, runs, viewerUserId],
  );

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
  }, [adapted.conversation?.messages.length, activeRunId, jobs.length]);

  const {
    working,
    stopping,
    busyQueue,
    composerError,
    setComposerError,
    turnAnswers,
    deliverPrompt,
    enqueueNewJob,
    tellItNow,
    removeBusyMessage,
    handleStop,
  } = useBotTurns({
    bot,
    activeRunId,
    viewerUserId,
    selectedDeviceId: targetDeviceId,
    selectedDeviceName: targetDeviceName,
    deviceOnline,
    root: envSummary?.root,
  });

  const deviceNameOf = useCallback(
    (id: string) => host.trustedDevices.find((d) => d.device_id === id)?.name || id,
    [host.trustedDevices],
  );

  const interruptedJob = useMemo(
    () => jobs.find((job) => job.state === "interrupted") ?? null,
    [jobs],
  );
  const reportedJobs = useMemo(() => jobs.filter((job) => Boolean(job.report)).slice(0, 3), [jobs]);

  const resolveCodeReviewFolder = useCallback(
    (review: BotCodeReviewData) =>
      review.repositoryFolder ||
      bot?.locationOverride ||
      envSummary?.root ||
      bot?.card?.allowed_projects?.[0] ||
      "",
    [bot?.card?.allowed_projects, bot?.locationOverride, envSummary?.root],
  );

  const isLocalTarget =
    !targetDeviceId || targetDeviceId === "local" || targetDeviceId === currentDeviceId;

  const handlePushBranch = useCallback(
    (branch: string, _job: BotJobRecord, review: BotCodeReviewData) =>
      dispatchBotBranchPush({
        branch,
        folder: resolveCodeReviewFolder(review),
        isLocalTarget,
        deliverPrompt,
      }),
    [deliverPrompt, isLocalTarget, resolveCodeReviewFolder],
  );

  const handleOpenDraftPr = useCallback(
    (branch: string, job: BotJobRecord, review: BotCodeReviewData) =>
      dispatchBotDraftPr({
        branch,
        job,
        review,
        folder: resolveCodeReviewFolder(review),
        isLocalTarget,
        deliverPrompt,
      }),
    [deliverPrompt, isLocalTarget, resolveCodeReviewFolder],
  );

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
    if (!trimmed) return;
    if (!working && !deviceReadiness.canSend && !targetDeviceId) {
      setComposerError("Choose a device before sending.");
      return;
    }
    void deliverPrompt(trimmed).then((ok) => {
      if (ok) setDraft("");
    });
  }

  function submitTellNow() {
    const trimmed = draft.trim();
    if (!trimmed) return;
    void tellItNow(trimmed).then((ok) => {
      if (ok) setDraft("");
    });
  }

  function submitNewJob() {
    const trimmed = draft.trim();
    if (!trimmed) return;
    void enqueueNewJob(trimmed).then((ok) => {
      if (ok) setDraft("");
    });
  }

  const statusLabel =
    session?.status === "needs_you" || questions.length > 0
      ? "Needs you"
      : session?.status === "working" || working
        ? "Working"
        : "Idle";

  const botState =
    session?.status === "needs_you" || questions.length > 0
      ? "needs_you"
      : session?.status === "working" || working
        ? "working"
        : "idle";

  const header = (
    <ChannelHeader
      leading={
        <BotIcon
          state={botState}
          seed={bot.botId}
          variant={bot.avatar ?? undefined}
          className="h-6 w-6"
        />
      }
      name={bot.name}
      topic={targetDeviceName || "Choose a device"}
      actionsLabel="Bot tools"
      actions={headerActions}
    />
  );

  const activityContent = (
    <BotDetails bot={bot} host={host} statusLabel={statusLabel} onEdit={() => setEditing(true)} />
  );

  const canSendCurrent = working || (deviceReadiness.canSend && Boolean(targetDeviceId));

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
          <BotApprovalBanner bot={bot} questions={questions} />

          <BotQueueBanner
            bot={bot}
            stopping={stopping}
            reconnecting={reconnecting}
            waitingQueue={waitingQueue}
            interruptedJob={interruptedJob}
            busyQueue={busyQueue}
            reachableOptions={host.reachableOptions}
            deviceNameOf={deviceNameOf}
            onForceStop={() => void handleStop()}
            onTellNow={(text, id) => void tellItNow(text, id)}
            onRemoveBusyItem={removeBusyMessage}
            onContinueHere={(job) =>
              void deliverPrompt(`Continue interrupted job: ${job.title}`, {
                deviceId: currentDeviceId || targetDeviceId,
              })
            }
            onRefresh={() => void host.refreshHostState(true)}
          />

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
                            state={botState}
                            seed={bot.botId}
                            variant={bot.avatar ?? undefined}
                            className="h-10 w-10"
                          />
                        }
                        title={bot.name}
                        line={
                          bot.card?.job ||
                          bot.instructions ||
                          "This is the start of the conversation."
                        }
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

              {reportedJobs.length > 0 ? (
                <div className="flex flex-col gap-3 px-4 pb-3">
                  {reportedJobs.map((job) => (
                    <BotJobReportCard
                      key={job.id}
                      job={job}
                      onPushBranch={handlePushBranch}
                      onOpenDraftPr={handleOpenDraftPr}
                    />
                  ))}
                </div>
              ) : null}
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
              onQueue={working ? submitNewJob : undefined}
              submitLabel={working ? "Next pause" : undefined}
              disabled={false}
              sendBlocked={!canSendCurrent}
              busy={false}
              validationMessage={
                composerError ??
                (!working && !deviceReadiness.canSend ? deviceReadiness.reason : undefined)
              }
              items={composerItems}
              end={
                <>
                  {deviceControl}
                  {working && draft.trim() ? (
                    <>
                      <Button size="sm" variant="quiet" onClick={submitNewJob}>
                        New job
                      </Button>
                      <Button size="sm" variant="secondary" onClick={submitTellNow}>
                        Tell it now
                      </Button>
                    </>
                  ) : null}
                  {working ? (
                    <IconButton
                      label={stopping ? "Force stop" : "Stop run"}
                      onClick={() => void handleStop()}
                    >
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
                working
                  ? `Message ${bot.name} (joins at next pause, or click Tell it now)…`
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
