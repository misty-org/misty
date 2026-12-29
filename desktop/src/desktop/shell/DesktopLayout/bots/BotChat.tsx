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
import {
  uploadFiles,
  useChatFiles,
  wordsFor,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/chat_files";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/workbench/workspaces/ThreadComposer";
import { useChatReply } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_chat_reply";
import { useSessionDraft } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_session_draft";
import { useTranscriptScroll } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_transcript_scroll";
import { WorkspacePromptQueue } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspacePromptQueue";
import { changeBot } from "./bot_cards";
import { refreshWaiting } from "./bot_chats";
import { useBotControllerStore } from "./bot_controller";
import { buildBotThread, shownPrompt } from "./bot_thread_transcript";
import { BotJobCards } from "./BotJobCards";
import { BotMentionReply } from "./BotMentionReply";
import { QuestionCard } from "./BotQuestions";
import { offlineLine, useBotChat } from "./use_bot_chat";
import { useBotComposer } from "./use_bot_composer";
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
  onAbout,
  onEditSchedule,
  onSignInPage,
}: {
  bot: StoredBotRecord;
  /** Its one chat, or what it does for a group. */
  chatId: string;
  computer: BotComputer;
  onAbout(): void;
  /** Opens Automations, at one of them or at all of this Bot's. */
  onEditSchedule(automationId?: string): void;
  onSignInPage(tabId: string): void;
}) {
  const bar = useBotComposer({ bot, computer, onAbout, onSchedules: () => onEditSchedule() });
  const chat = useBotChat(bot, chatId, computer);
  const questions = useOpenQuestions(chat.questions);
  const waitingAgents = useWaitingAgents(chatId);
  const [draft, setDraft] = useSessionDraft("bot", bot.botId, chatId);
  const { files, setFiles, composer: fileProps } = useChatFiles("bot", bot.botId, chatId);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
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
    chat.runs.filter(({ run, scheduled }) => !scheduled && !isWakePrompt(run.prompt)),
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
  // Sending something again sends what the Bot was really given, notes included.
  const again = (shown: string) =>
    void chat.send(
      chat.runs.findLast(({ run }) => shownPrompt(run.prompt) === shown)?.run.prompt ?? shown,
    );

  const submit = () => {
    const typed = wordsFor(draft, files);
    if (!typed) return;
    const text = reply.takeReply(typed);
    // A message that couldn't be sent comes back with the words it answered.
    const words = reply.quote ? text : draft;
    setDraft("");
    setFiles([]);
    const send = async () =>
      chat.send(text, { attachments: files.length ? await uploadFiles(files) : [] });
    void send()
      .catch((error: unknown) => {
        notify({ tone: "error", message: errorText(error) });
        return false;
      })
      .then((sent) => {
        if (sent) return;
        setDraft((current) => current || words);
        setFiles(files);
      });
  };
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

  return (
    <AgentWorkspaceFrame
      agent={agent}
      messages={thread.conversation?.messages}
      conversationId={chatId}
      channelId={chatId}
      channelName={bot.name}
      tools={false}
    >
      <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col">
        <div
          ref={transcriptRef}
          onScroll={showEarlier}
          data-slot="bot-conversation-stream"
          className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
        >
          <TurnAnswersContext.Provider value={noAnswers}>
            <AgentConversationTranscript
              showCreate={false}
              onCreate={() => {}}
              onRunPlan={(prompt) => void chat.send(prompt)}
              onKeepPlanning={() => {}}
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
          </TurnAnswersContext.Provider>
        </div>

        <ComposerDock column>
          <ChatEndedNote message={endedMessage} />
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
          <ThreadComposer
            value={draft}
            setDraft={setDraft}
            {...fileProps}
            textareaRef={textareaRef}
            onSubmit={submit}
            sendBlocked={Boolean(offline)}
            working={working}
            stopping={chat.stopping}
            onStop={chat.stop}
            usage={{
              conversationId: chatId,
              engine: bot.provider,
              hostId: computer.here ? undefined : `device:${computer.id}`,
            }}
            attachedChips={reply.chip}
            items={bar.items}
            path={bar.path}
            placeholder={`Message ${bot.name}`}
          />
        </ComposerDock>
      </div>
    </AgentWorkspaceFrame>
  );
}
