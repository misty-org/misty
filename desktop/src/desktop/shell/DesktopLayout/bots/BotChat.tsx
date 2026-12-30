import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BotIcon,
  Button,
  ChannelWelcome,
  ComposerDock,
  ComposerStatusRow,
  composerScrollClass,
  notify,
} from "@misty/ui";
import type { BotFactData, BotJobRecord } from "@misty/work/bots/bot_job_types";
import { mentionOf } from "@misty/work/bots/bot_mentions";
import { isWakePrompt } from "@misty/work/conversation/went_on";
import { botRunId, type QueuedMessage } from "@misty/work/host/queued_messages";
import { useOpenQuestions } from "@/features/agents";
import { ChatFind, botChatFindKey } from "@/features/chat-find";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import {
  AgentConversationTranscript,
  ChatEndedNote,
  TurnAnswersContext,
  baseTurnItems,
  seedTurnItems,
  useChatEnded,
  useWaitingAgents,
  type TurnAnswers,
} from "@/features/agents/transcript";
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import type { StoredBotRecord } from "@/features/sessions";
import type { AgentProfile } from "@/shared/schemas";
import { errorText } from "@/shared/lib/format";
import { useChatFiles } from "@/desktop/shell/DesktopLayout/build-page/workspaces/chat_files";
import { useChatReply } from "@/desktop/shell/DesktopLayout/build-page/workspaces/UseChatReply";
import { useSetSessionDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/use_session_draft";
import { useTranscriptScroll } from "@/desktop/shell/DesktopLayout/build-page/workspaces/use_transcript_scroll";
import { WorkspacePromptQueue } from "@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspacePromptQueue";
import { changeBot } from "./bot_cards";
import { refreshWaiting } from "./bot_chats";
import { useBotControllerStore } from "./bot_controller";
import { buildBotThread, shownPrompt } from "./bot_thread_transcript";
import { BotComposer } from "./BotComposer";
import { BotJobCards } from "./BotJobCards";
import { BotMentionReply } from "./BotMentionReply";
import { QuestionCard } from "./BotQuestions";
import { offlineLine, useBotChat } from "./use_bot_chat";
import { useBotComposer } from "./UseBotComposer";
import {
  BotSimpleBubbleTranscript,
  NextStepsActionGroup,
  extractNextSteps,
} from "./BotChatEnhancements";
import { AgentProposalAndSecretCards } from "@/features/agents/transcript";
import { AgentVoiceCallBar } from "@/features/agents/voice_calls";
import type { BotComputer } from "./use_computers";

/** A Bot asks through its own question cards, so no turn takes an answer in place. */
const noAnswers: TurnAnswers = {
  mayAnswer: () => false,
  answer: () => Promise.resolve(),
  notesInComposer: false,
};

/** A Bot whose card needs its owner's signature again before it works. */
function ConfirmAgain({ bot }: { bot: StoredBotRecord }) {
  const [busy, setBusy] = useState(false);
  const confirm = () => {
    setBusy(true);
    void changeBot(bot.botId, {}, `Confirm ${bot.name}`)
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }))
      .finally(() => setBusy(false));
  };
  return (
    <ComposerStatusRow
      actions={
        <Button size="sm" variant="quiet" disabled={busy} onClick={confirm}>
          Confirm
        </Button>
      }
    >
      {`Confirm ${bot.name} on this device before it works again.`}
    </ComposerStatusRow>
  );
}

/** The chat with a Bot. It looks and works as a thread does. */
export function BotChat({
  bot,
  chatId,
  computer,
  showAllSteps,
  onShowAllSteps,
  onAbout,
  onEditSchedule,
  onSignInPage,
}: {
  bot: StoredBotRecord;
  /** Its one chat, or what it does for a group. */
  chatId: string;
  computer: BotComputer;
  /** Shows each step of its work, not only what was said. */
  showAllSteps: boolean;
  onShowAllSteps(): void;
  onAbout(): void;
  /** Opens the schedules, at one of them or at all of this Bot's. */
  onEditSchedule(automationId?: string): void;
  onSignInPage(tabId: string): void;
}) {
  const bar = useBotComposer({ bot, computer, onAbout, onSchedules: () => onEditSchedule() });
  const chat = useBotChat(bot, chatId, computer);
  const questions = useOpenQuestions(chat.questions);
  const waitingAgents = useWaitingAgents(chatId);
  const setDraft = useSetSessionDraft("bot", bot.botId, chatId);
  const { files, setFiles, composer: fileProps } = useChatFiles("bot", bot.botId, chatId);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const chatRootRef = useRef<HTMLDivElement>(null);
  const reply = useChatReply(["bot", bot.botId, chatId], textareaRef, setDraft);
  const working = Boolean(chat.activeRunId);

  const agent = useMemo(
    () => ({ id: bot.botId, name: bot.name, engine: bot.provider }) as AgentProfile,
    [bot.botId, bot.name, bot.provider],
  );
  const thread = useMemo(
    () => buildBotThread(bot, chatId, chat.runs, bot.account || "local"),
    [bot, chat.runs, chatId],
  );
  const endedMessage = useChatEnded(
    chatId,
    chat.runs.filter(({ run }) => !isWakePrompt(run.prompt)),
  );
  useEffect(() => {
    for (const { entry, result } of thread.perRun) {
      if (!result.turnItems.length) continue;
      const live = ["accepted", "streaming", "needs_input"].includes(entry.status);
      (live ? baseTurnItems : seedTurnItems)(entry.run.id, result.turnItems);
    }
  }, [thread.perRun]);
  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: true,
    conversationId: chatId,
    conversation: thread.conversation,
    working,
    hasOlder: chat.hasOlder,
    loadOlder: chat.loadOlder,
  });

  const turnOfMessage = useMemo(() => {
    const byRun = new Map(chat.jobs.map((job) => [job.id, job]));
    const byMessage = new Map<
      string,
      { job?: BotJobRecord; answer: string; mention: ReturnType<typeof mentionOf> }
    >();
    for (const { entry, result } of thread.perRun) {
      const { messages } = result.conversation;
      const answer = messages.findLast(
        (message) => message.role === "assistant" && message.content.trim(),
      );
      const turn = {
        job: byRun.get(entry.run.id),
        answer: answer?.content.trim() ?? "",
        mention: entry.status === "completed" ? mentionOf(entry.run.prompt) : null,
      };
      for (const message of messages) byMessage.set(message.id, turn);
    }
    return byMessage;
  }, [chat.jobs, thread.perRun]);
  const switchStartedAgent = useCallback(
    async (started: BotFactData["agent"], engineId: string) => {
      await chat.send(`Use ${engineDisplayName(engineId)} instead for “${started.title}”.`);
    },
    [chat],
  );
  const switchQuestionAgent = useCallback(
    async (engineId: string) => {
      await chat.send(`Use ${engineDisplayName(engineId)} instead.`);
    },
    [chat],
  );

  const afterTurn = useCallback(
    (ids: { promptId?: string; answerId?: string }) => {
      const turn = turnOfMessage.get(ids.answerId ?? "") ?? turnOfMessage.get(ids.promptId ?? "");
      if (!turn) return null;
      return (
        <>
          {turn.mention && turn.answer ? (
            <BotMentionReply botId={bot.botId} mention={turn.mention} draft={turn.answer} />
          ) : null}
          {turn.job ? (
            <BotJobCards
              bot={bot}
              job={turn.job}
              answered={Boolean(turn.answer)}
              availableAgents={computer.engines}
              onEditSchedule={onEditSchedule}
              onSwitchAgent={switchStartedAgent}
            />
          ) : null}
        </>
      );
    },
    [bot, computer.engines, onEditSchedule, switchStartedAgent, turnOfMessage],
  );
  const chatRef = useRef(chat);
  chatRef.current = chat;
  // Sending something again sends what the Bot was really given, notes included.
  const again = useCallback((shown: string) => {
    const latest = chatRef.current;
    void latest.send(
      latest.runs.findLast(({ run }) => shownPrompt(run.prompt) === shown)?.run.prompt ?? shown,
    );
  }, []);

  const answered = (id: string) => {
    useBotControllerStore.getState().removeQuestion(chatId, id);
    void refreshWaiting().catch(() => undefined);
  };
  const queued = chat.waiting.filter((message) => botRunId(message.id) !== chat.activeRunId);
  const withQueued = (id: string, act: (message: QueuedMessage) => void) => {
    const message = queued.find((item) => item.id === id);
    if (message) act(message);
    return Boolean(message);
  };
  const offline = computer.online ? "" : offlineLine(bot.name, computer.name);
  const lastAssistantMessage = useMemo(() => {
    const msgs = thread.conversation?.messages;
    if (!msgs?.length) return undefined;
    const last = msgs[msgs.length - 1];
    return last?.role === "assistant" ? last : undefined;
  }, [thread.conversation?.messages]);

  const detailedNextSteps = useMemo(
    () => (lastAssistantMessage ? extractNextSteps(lastAssistantMessage.content || "").steps : []),
    [lastAssistantMessage],
  );

  return (
    <AgentWorkspaceFrame
      agent={agent}
      messages={thread.conversation?.messages}
      conversationId={chatId}
      channelId={chatId}
      channelName={bot.name}
      tools={false}
    >
      <div ref={chatRootRef} className="relative flex h-full min-h-0 min-w-0 flex-1 flex-col">
        <ChatFind
          findKey={botChatFindKey(bot.botId, chatId)}
          rootRef={chatRootRef}
          hasOlder={chat.hasOlder}
          loadOlder={chat.loadOlder}
        />
        <div
          ref={transcriptRef}
          onScroll={showEarlier}
          data-slot="bot-conversation-stream"
          className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
        >
          {!showAllSteps && (thread.conversation?.messages?.length ?? 0) > 0 ? (
            <BotSimpleBubbleTranscript
              chatId={chatId}
              botId={bot.botId}
              botName={bot.name}
              botAvatar={bot.avatar}
              messages={thread.conversation?.messages ?? []}
              working={working}
              disabled={Boolean(offline)}
              onSendPrompt={(prompt) => void chat.send(prompt)}
              onReplyMessage={offline ? undefined : (msg) => reply.onReply(msg.content)}
              onRetry={again}
              afterTurn={afterTurn}
              waitingAgents={waitingAgents}
              onExpandDetailed={onShowAllSteps}
            />
          ) : (
            <TurnAnswersContext.Provider value={noAnswers}>
              <AgentConversationTranscript
                showCreate={false}
                onCreate={() => {}}
                emptyContent={
                  <div className="px-4">
                    <ChannelWelcome
                      mark={
                        <BotIcon
                          state="idle"
                          seed={bot.botId}
                          variant={bot.avatar ?? undefined}
                          className="size-10"
                        />
                      }
                      title={bot.name}
                      line={bot.card.job || "Say hello."}
                    />
                  </div>
                }
                view={{
                  personal: true,
                  conversation: thread.conversation,
                  agent,
                  working,
                  onRetry: again,
                  onReply: offline ? undefined : reply.onReply,
                  onEdit: offline ? undefined : reply.onEdit,
                  afterTurn,
                  waitingAgents,
                }}
              />
              {detailedNextSteps.length > 0 ? (
                <div className="mx-auto w-full max-w-209 px-4 pb-4">
                  <NextStepsActionGroup
                    steps={detailedNextSteps}
                    disabled={Boolean(offline) || working}
                    onSend={(prompt) => void chat.send(prompt)}
                  />
                </div>
              ) : null}
            </TurnAnswersContext.Provider>
          )}
        </div>

        <ComposerDock column>
          <ChatEndedNote message={endedMessage} />
          <AgentVoiceCallBar
            conversationId={chatId}
            botId={bot.botId}
            agentName={bot.name}
            messages={thread.conversation?.messages}
            disabled={Boolean(offline)}
            onSendMessage={(msg) => chat.send(msg)}
          />
          <AgentProposalAndSecretCards
            conversationId={chatId}
            botId={bot.botId}
            messages={thread.conversation?.messages}
            onSendFollowup={(msg) => void chat.send(msg)}
          />
          {questions.map((question) => (
            <QuestionCard
              key={question.id}
              question={question}
              bot={bot}
              computer={computer}
              onAnswered={answered}
              onSignInPage={onSignInPage}
              onSwitchAgent={switchQuestionAgent}
            />
          ))}
          {bot.requiresReconfirm ? <ConfirmAgain bot={bot} /> : null}
          <WorkspacePromptQueue
            conversationId={chatId}
            queue={queued.map((message) => ({
              id: message.id,
              text: shownPrompt(message.text),
              files: message.attachments.length ? message.attachments : undefined,
              ownerUserId: bot.account,
              createdAt: Date.parse(message.createdAt),
            }))}
            canSteer={working}
            steersFiles
            onCancel={(id) => withQueued(id, chat.takeBack)}
            onSteer={(_text, id) => Promise.resolve(withQueued(id, chat.tellNow))}
          />
          {offline ? <ComposerStatusRow>{offline}</ComposerStatusRow> : null}
          <BotComposer
            botId={bot.botId}
            chatId={chatId}
            send={chat.send}
            reply={reply}
            files={files}
            setFiles={setFiles}
            {...fileProps}
            textareaRef={textareaRef}
            sendBlocked={Boolean(offline)}
            working={working}
            stopping={chat.stopping}
            onStop={chat.stop}
            usage={{
              conversationId: chatId,
              engine: bot.provider,
              hostId: computer.here ? undefined : `device:${computer.id}`,
            }}
            items={bar.items}
            path={bar.path}
            placeholder={`Message ${bot.name}`}
          />
        </ComposerDock>
      </div>
    </AgentWorkspaceFrame>
  );
}
