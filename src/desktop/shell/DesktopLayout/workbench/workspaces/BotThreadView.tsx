import { Bot, Pencil, Square, Wrench } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  BotIcon,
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
import { AgentWorkspaceFrame } from "@/features/agents/methods/AgentWorkspaceFrame";
import {
  AgentTypingLine,
  AgentConversationTranscript,
  TurnAnswersContext,
  baseTurnItems,
  seedTurnItems,
} from "@/features/agents/transcript";
import type { BotThreadRun } from "@/features/agents/bot_runs";
import { useBotsStore, useSessionRegistry } from "@/features/sessions";
import type { AgentProfile } from "@/shared/schemas";
import { BotEditorDialog } from "@/desktop/shell/DesktopLayout/workbench/BotEditorDialog";
import { BotBlockedBanner } from "./BotBlockedBanner";
import { BotDelegations } from "./BotDelegations";
import { BotDetails } from "./BotDetails";
import { BotSchedules } from "./BotSchedules";
import { discoverBotCatalog } from "./bot_catalog";
import { useBotControllerStore } from "./bot_controller";
import { useBotDelegationForm } from "./use_bot_delegation_form";
import { useBotHost } from "./use_bot_host";
import { useBotScheduleForm } from "./use_bot_schedule_form";
import { useBotTurns } from "./use_bot_turns";
import { buildBotThread } from "./bot_thread_transcript";
import { useWorkComposerControls } from "./WorkComposerControls";

const EMPTY_RUNS: BotThreadRun[] = [];

export function BotThreadView({ botId }: { botId: string }) {
  const bot = useBotsStore((state) => state.botsById[botId]);
  const upsertBot = useBotsStore((state) => state.upsertBot);
  const deleteBot = useBotsStore((state) => state.deleteBot);
  const session = useSessionRegistry((state) =>
    bot ? state.sessionsById[bot.sessionId] : undefined,
  );
  const allSessions = useSessionRegistry((state) => state.sessionsById);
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
  const overviewOpen = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  const [editing, setEditing] = useState(false);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const transcriptRef = useRef<HTMLDivElement | null>(null);

  const host = useBotHost(bot);
  const { hosts, deviceOnline, envSummary, providerStatus } = host;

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

  // One normalized transcript across all runs in this Bot's continuous thread.
  const adapted = useMemo(
    () => (bot ? buildBotThread(bot, runs, viewerUserId) : { perRun: [], conversation: undefined }),
    [bot, runs, viewerUserId],
  );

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

  const { working, composerError, setComposerError, turnAnswers, deliverPrompt, handleStop } =
    useBotTurns({
      bot,
      activeRunId,
      viewerUserId,
      deviceOnline,
      blockedMessage,
      root: envSummary?.root,
    });
  const delegationForm = useBotDelegationForm(bot, catalog);
  const scheduleForm = useBotScheduleForm(bot);

  const localDevice = useMemo(
    () => ({
      platform: devicePlatform(typeof navigator === "undefined" ? "" : navigator.userAgent),
      label: bot?.deviceName || bot?.deviceId || "Remote",
    }),
    [bot?.deviceId, bot?.deviceName],
  );
  const { items: composerItems, deviceControl } = useWorkComposerControls({
    account: bot?.account ?? "",
    scope: `bot:${botId}`,
    conversationId: bot?.sessionId ?? "",
    engine: bot?.provider || undefined,
    localDevice,
    disabled: Boolean(blockedMessage) || working,
  });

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
    if (!trimmed || working || blockedMessage) return;
    setDraft("");
    void deliverPrompt(trimmed);
  }

  const statusLabel =
    session?.status === "needs_you"
      ? "Needs you"
      : session?.status === "working" || working
        ? "Working"
        : "Idle";

  const botState =
    session?.status === "needs_you"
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
      topic={blockedMessage ? `${bot.deviceName || bot.deviceId}, offline` : undefined}
      actionsLabel="Bot tools"
      actions={headerActions}
    />
  );

  const activityContent = (
    <BotDetails bot={bot} host={host} statusLabel={statusLabel} onEdit={() => setEditing(true)}>
      <BotDelegations
        delegations={delegations}
        workspaces={catalog?.workspaces ?? []}
        form={delegationForm}
      />
      <BotSchedules
        schedules={schedules}
        deviceOnline={deviceOnline}
        working={working}
        form={scheduleForm}
      />
    </BotDetails>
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
            <BotBlockedBanner bot={bot} host={host} message={blockedMessage} />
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
                            state={botState}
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
