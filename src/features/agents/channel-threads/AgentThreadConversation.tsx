import type { LatestQueueEdit } from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  cn,
  ComposerDock,
  composerScrollClass,
  PaneLoading,
  ErrorState,
  TimelineMinimap,
  notify,
} from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { useChatTyping } from "@/features/agents/spaces-gateway/space_chat_parts";
import {
  useSpaceMembers,
  type SpaceChannelInfo,
  type SpaceMemberInfo,
} from "@/features/agents/spaces-gateway/spaces_gateway";
import type { AgentProfile } from "@/shared/schemas";
import { useStableCallback } from "@/shared/hooks/use_stable_callback";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import {
  readThreadDraft,
  threadDraftKey,
  writeThreadDraft,
} from "@/features/agents/conversations/composer/prompt_stash";
import { PrivateSecretCheck } from "./PrivateSecretCheck";
import { usePrivatePromptHistory } from "./use_private_prompt_history";
import { useGlobalMistyAttachments } from "@/features/agents/conversations/composer/use_global_misty_attachments";
import { useCollaborationComposer } from "@/features/agents/plans/use_collaboration_composer";
import { usePermissionMode } from "@/features/agents/plans/permission_mode";
import {
  ThreadCitations,
  useThreadCitations,
} from "@/features/agents/conversations/view/citations/ThreadCitations";
import { AssistantSelectionToolbar } from "@/features/agents/conversations/view/citations/AssistantSelectionToolbar";
import { ReviewDraftContext } from "@/features/agents/turns/turn_review";
import { AgentConversationTranscript } from "@/features/agents/conversations/view/AgentConversationTranscript";
import { AgentConversationComposer } from "@/features/agents/conversations/view/AgentConversationComposer";
import { AgentTypingLine } from "@/features/agents/conversations/view/AgentTypingLine";
import { AgentComposeError } from "@/features/agents/conversations/view/AgentComposeNotices";
import { useChatOptions } from "@/features/settings/chat_options";
import {
  ChatActivityVisibility,
  lastOwnPrompt,
} from "@/features/agents/conversations/view/chat_activity";
import { ThreadActivityAnnouncer } from "@/features/agents/conversations/view/ThreadActivityAnnouncer";
import { useChatScroll } from "@/shared/hooks/use_chat_scroll";
import { useThreadSubmit } from "./use_thread_submit";
import { conversationClass } from "@/features/agents/conversations/view/conversation_class";
import {
  SharedThreadToolsContext,
  type SharedThreadTools,
} from "@/features/agents/conversations/view/shared_thread_tools";
import {
  showSharedTurns,
  useThreadTurns,
} from "@/features/agents/conversations/view/thread_rewind";
import { ChatStart } from "@/features/agents/page/ChatStart";
import { threadAPI } from "./thread_api";
import type { ThreadPeople } from "./thread_conversation";
import { threadTranscript } from "./ThreadComments";
import {
  moveThreadFolder,
  runningPromptId,
  runningRunId,
  runsHere,
  stopThreadTurn,
} from "./thread_runner";
import { threadPromptLengthError } from "./thread_body";
import { answerThreadApproval, mayAnswerTurn } from "./thread_answers";
import { TurnAnswersContext, type TurnAnswers } from "@/features/agents/turns/turn_answers";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { itemList, waitingApprovals } from "@/features/agents/turns/turn_items";
import { mayStopTurn } from "./turn_stopper";
import { syncThreadFolder } from "./thread_folder_sync";
import { sharedTurns, threadPositions } from "./thread_moves";
import {
  loadOlder,
  loadThread,
  patchThreadRow,
  refreshPins,
  rowIn,
  useThreadStore,
} from "./thread_store";
import { ThreadQueueRows } from "./ThreadQueueRows";
import { useChannelDevicePicker } from "./ChannelDevicePicker";
import { HostedRunNotice } from "./HostedRunNotice";
import { ChatFind } from "@/features/chat-find";
import type { ThreadPlace } from "./thread_types";
import { turnEnded } from "./turn_reducer";
import "./thread_runtime";

const noMembers: SpaceMemberInfo[] = [];
const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

export function AgentThreadConversation({
  place,
  agent,
  title,
  accountId,
  canSend,
  guestChannel,
  privateChannel = false,
  canApprove = false,
  onCreateThread,
  onAskInSideChat,
  composer,
  findKey,
}: {
  place: ThreadPlace;
  agent: AgentProfile;
  title: string;
  accountId: string;
  canSend: boolean;
  guestChannel?: SpaceChannelInfo;
  privateChannel?: boolean;
  canApprove?: boolean;
  onCreateThread(text: string): void;
  onAskInSideChat?: (text: string, alternate?: boolean) => boolean;
  composer?: (working: boolean) => ReactNode;
  findKey?: string;
}) {
  const findRoot = useRef<HTMLElement>(null);
  const entry = useThreadStore((state) => state.threads[place.threadId]);
  const thread = useThreadStore((state) => rowIn(state, place.threadId));
  const members = useSpaceMembers(place.spaceId);
  const me = useUserStore((state) => state.me?.id || state.accountId || "");
  const myName = useUserStore((state) => state.me?.username || "");
  const [error, setError] = useState("");
  const draftScope = threadDraftKey(accountId, place);
  const { target: replyTarget, setReply, cite, remove, annotate } = useThreadCitations(draftScope);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const editLatest = useRef<LatestQueueEdit>(null);
  const placeKey = `${place.channelId}:${place.threadId}`;
  const placeRef = useRef(place);
  placeRef.current = place;
  useEffect(() => {
    void loadThread(placeRef.current);
    void syncThreadFolder(placeRef.current);
  }, [placeKey]);
  const people = useMemo<ThreadPeople>(
    () => ({
      me,
      nameOf: (userId) => {
        if (!userId) return "Someone";
        if (userId === me) return myName || "You";
        return members?.find((member) => member.user_id === userId)?.name || "Someone";
      },
      versionOf: (userId) =>
        members?.find((member) => member.user_id === userId)?.avatar_version ?? undefined,
    }),
    [me, myName, members],
  );

  const { conversation, timeline, comments, size } = useMemo(
    () => threadTranscript(entry, thread, agent.id, title, people),
    [entry, thread, agent.id, title, people],
  );

  const liveRunning = Boolean(
    entry && Object.values(entry.live).some((live) => !turnEnded(live.message)),
  );
  const working = Boolean(thread?.lease_user_id) || liveRunning;
  const localPrompt = runningPromptId(place.threadId);
  const stopPrompt = localPrompt ?? thread?.run_message_id;
  const moving = useThreadTurns((state) => Boolean(state.moving[place.threadId]));
  const positions = useMemo(() => (entry ? threadPositions(entry.messages) : undefined), [entry]);
  useEffect(() => {
    if (positions) showSharedTurns(placeRef.current.threadId, sharedTurns(positions));
  }, [positions]);

  const newestSeq = entry?.messages[entry.messages.length - 1]?.row.seq ?? 0;
  const readSeq = thread?.read_seq ?? 0;
  useEffect(() => {
    if (!newestSeq || newestSeq <= readSeq) return;
    const read = () => {
      if (document.visibilityState !== "visible") return;
      const at = placeRef.current;
      void threadAPI
        .read(at.spaceId, at.channelId, at.threadId, newestSeq)
        .then((answer) => patchThreadRow(at.threadId, { read_seq: answer.read_seq }))
        .catch(() => undefined);
    };
    read();
    document.addEventListener("visibilitychange", read);
    return () => document.removeEventListener("visibilitychange", read);
  }, [newestSeq, readSeq]);

  const chat = useChatOptions();
  const scroll = useChatScroll({
    initialId: lastOwnPrompt(conversation?.messages, chat.openThreadsAtLastUserMessage),
    memoryKey: `thread:${place.threadId}`,
    ready: Boolean(entry?.loaded && !(entry.error && !entry.messages.length)),
    size,
    loadOlder: entry?.hasOlder
      ? () => loadOlder(placeRef.current).catch((reason: unknown) => setError(errorText(reason)))
      : undefined,
  });
  const scrollRef = scroll.scrollRef;

  const typing = useChatTyping({
    spaceId: place.spaceId,
    conversationId: place.channelId,
    threadId: place.threadId,
    currentUserId: me,
    members: members ?? noMembers,
  });
  const setDraft = (value: string | ((previous: string) => string)) => {
    const store = useMistyStore.getState();
    if (store.accountId !== accountId) return;
    const next = typeof value === "function" ? value(readThreadDraft(store, draftScope)) : value;
    useMistyStore.setState(writeThreadDraft(store, draftScope, next));
    if (canSend) typing.onTextInput(next);
  };
  const attachments = useGlobalMistyAttachments({
    sharedAccountId: accountId,
    activeConversationId: place.threadId,
    newConversation: async () => place.threadId,
    onError: setError,
  });
  const collaboration = useCollaborationComposer({
    accountId,
    conversationId: place.threadId,
    clearDraft: () => setDraft(""),
  });
  const permission = usePermissionMode(place.threadId);
  const answers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: (runId) => {
        const state = useThreadStore.getState();
        return mayAnswerTurn(
          state.threads[place.threadId],
          runId,
          me,
          canApprove,
          rowIn(state, place.threadId)?.lease_user_id,
        );
      },
      answer: (runId, requestId, decision) =>
        answerThreadApproval(placeRef.current, runId, requestId, decision),
      notesInComposer: true,
    }),
    [place.threadId, me, canApprove],
  );
  const liveRuns = Object.values(entry?.live ?? {})
    .map((turn) => turn.invocationId)
    .filter(Boolean)
    .join(" ");
  const waitingCard = useTurnItemsStore((state) => {
    for (const runId of liveRuns ? liveRuns.split(" ") : []) {
      const card = waitingApprovals(itemList(state.byRun[runId]))[0];
      if (card) return `${runId} ${card.requestId}`;
    }
    return "";
  });
  const [denyRun, denyRequest] = waitingCard ? waitingCard.split(" ") : ["", ""];
  const denies = Boolean(denyRun) && answers.mayAnswer(denyRun!);
  const readPromptHistory = usePrivatePromptHistory(place, accountId, me, canSend && !denies);
  const queueRun =
    privateChannel && working && !moving && canSend && !denies
      ? runningRunId(place.threadId)
      : undefined;
  const send = useThreadSubmit({
    accountId,
    place,
    agentId: agent.id,
    canSend,
    queueRun,
    hasFiles: Boolean(attachments.attachments.length),
    reply: replyTarget,
    deny: denies && denyRun && denyRequest ? { run: denyRun, request: denyRequest } : undefined,
    clearDraft: () => {
      setDraft("");
      setReply("");
    },
    setReply,
    reportError: setError,
  });

  const nonceRows = useCallback(
    (message: GlobalAiMessage) => entry?.messages.find((item) => item.nonce === message.id)?.row,
    [entry],
  );
  const tools = useMemo<SharedThreadTools>(
    () => ({
      createThread: (_message, text) => onCreateThread(text),
      pin: (message, pinned) => {
        const row = nonceRows(message);
        if (!row) return;
        const at = placeRef.current;
        void threadAPI
          .pin(at.spaceId, at.channelId, at.threadId, row.id, pinned)
          .then(() => refreshPins(at))
          .catch((reason: unknown) => notify({ message: errorText(reason), tone: "error" }));
      },
      turnMove: (message) => {
        if (!canSend || !positions) return undefined;
        const index = positions.chain.findIndex((turn) => turn.nonce === message.id);
        const turn = positions.chain[index];
        if (!turn?.done || index === positions.current) return undefined;
        return {
          back: index < positions.current,
          reason: working || moving ? "Wait for the turn to end" : undefined,
          run: () =>
            void moveThreadFolder(placeRef.current, turn.nonce).catch((reason: unknown) =>
              notify({ message: errorText(reason), tone: "error" }),
            ),
        };
      },
    }),
    [nonceRows, onCreateThread, canSend, positions, working, moving],
  );

  const editPrompt = useStableCallback((text: string) => {
    setDraft(text);
    textareaRef.current?.focus();
  });
  const draftReview = useStableCallback((comment: string) => {
    if (!canSend || denies || composer || !textareaRef.current?.isConnected) return;
    setDraft((previous) => [previous.trimEnd(), comment].filter(Boolean).join("\n\n"));
    const field = textareaRef.current;
    requestAnimationFrame(() => {
      if (field.isConnected && textareaRef.current === field) field.focus();
    });
  });
  const replyTo = useStableCallback((quote: string, mine: boolean) => {
    setReply(quote, mine);
    textareaRef.current?.focus();
  });
  const devicePicker = useChannelDevicePicker(place);

  if (!entry?.loaded) return <PaneLoading label="Loading the thread" />;
  if (entry.error && !entry.messages.length)
    return (
      <ErrorState
        title="This thread couldn't load"
        line={entry.error}
        action={{ label: "Try again", onClick: () => void loadThread(placeRef.current) }}
      />
    );

  return (
    <TurnAnswersContext.Provider value={answers}>
      <SharedThreadToolsContext.Provider value={tools}>
        <section
          ref={findRoot}
          className={conversationClass}
          data-empty={!size}
          aria-label={`${agent.name} thread`}
        >
          {canSend && !denies && !composer && !moving && (
            <AssistantSelectionToolbar
              key={`selection:${draftScope}`}
              root={findRoot}
              onAskInSideChat={onAskInSideChat}
              onCite={(source) => {
                const input = textareaRef.current;
                if (!input?.isConnected || useMistyStore.getState().accountId !== accountId)
                  return false;
                cite(source);
                input.focus({ preventScroll: true });
                return true;
              }}
            />
          )}
          <ThreadActivityAnnouncer
            key={`activity:${draftScope}`}
            messages={conversation?.messages}
            working={working}
            awaitingApproval={!!waitingCard}
            mode={chat.screenReaderAnnouncements}
          />
          <HostedRunNotice channelId={place.channelId} />
          <ChatFind
            findKey={findKey ?? place.threadId}
            rootRef={findRoot}
            hasOlder={entry.hasOlder}
            loadOlder={() => loadOlder(placeRef.current)}
          />
          <TimelineMinimap key={`timeline:${draftScope}`} root={findRoot} items={timeline} />
          <div
            className={cn(
              "peer-data-[gutter=full]/timeline:pl-6 peer-data-[gutter=compact]/timeline:pl-2",
              "agent-conversation-scroll misty-scrollbar-flush misty-scrollbar-stable min-h-0 flex-1 overflow-auto overscroll-contain [overflow-anchor:none]",
              composerScrollClass,
            )}
            ref={scrollRef}
            onScroll={scroll.onScroll}
          >
            <ReviewDraftContext.Provider
              value={canSend && !denies && !composer ? draftReview : undefined}
            >
              <ChatActivityVisibility.Provider value={chat.toolCallVisibility}>
                <AgentConversationTranscript
                  view={{
                    conversation,
                    renderAfter: comments,
                    agent,
                    working,
                    onRetry: (prompt) => void send(prompt),
                    onEdit: editPrompt,
                    onReply: replyTo,
                  }}
                  plan={collaboration.proposedPlan}
                  planHistory={collaboration.state?.planHistory}
                  onRunPlan={(prompt) => void send(prompt)}
                  onKeepPlanning={() => textareaRef.current?.focus()}
                  emptyContent={comments?.() ?? <ChatStart agent={agent} />}
                  showCreate={false}
                  onCreate={() => undefined}
                />
              </ChatActivityVisibility.Provider>
            </ReviewDraftContext.Provider>
          </div>
          {composer ? (
            composer(working)
          ) : (
            <ComposerDock className="agent-compose-area">
              {privateChannel && canSend && !moving && me === accountId && (
                <PrivateSecretCheck place={place} account={me} agent={agent} thread={thread} />
              )}
              <AgentTypingLine
                conversation={conversation}
                agent={agent}
                working={working}
                people={typing.names.map((person) => person.name)}
              />
              <AgentComposeError error={error || null} dismiss={() => setError("")} />
              <ThreadCitations
                key={draftScope}
                root={findRoot}
                agentName={agent.name}
                target={replyTarget}
                remove={remove}
                annotate={annotate}
              />
              <AgentConversationComposer
                agent={agent}
                canSend={canSend}
                validatePrompt={
                  denies || (working && runsHere(place.threadId))
                    ? undefined
                    : threadPromptLengthError
                }
                accountId={accountId}
                conversationId={place.threadId}
                threadPlace={canSend && !moving && !denies ? place : undefined}
                draftScope={draftScope}
                readPromptHistory={readPromptHistory}
                privateChannel={privateChannel}
                privateFilePlace={
                  privateChannel && canSend && !working && !denies && !moving ? place : undefined
                }
                reply={replyTarget}
                setReply={(target) => setReply(target?.text ?? "", target?.mine, target?.quotes)}
                stashEnabled={canSend && !denies}
                setDraft={setDraft}
                textareaRef={textareaRef}
                editLatest={editLatest}
                attachments={attachments}
                collaboration={collaboration}
                permission={permission}
                working={working}
                send={(review) => send(undefined, undefined, review)}
                queue={queueRun ? () => void send(undefined, queueRun) : undefined}
                reportError={setError}
                onStop={
                  mayStopTurn(me, thread, Boolean(localPrompt))
                    ? () => stopThreadTurn(place, stopPrompt)
                    : undefined
                }
                placeholder={
                  !canSend
                    ? "You can read this thread but not send to it"
                    : denies
                      ? "Say why to deny it"
                      : undefined
                }
                devicePicker={devicePicker}
                status={
                  <ThreadQueueRows
                    guest={guestChannel && { channel: guestChannel, field: textareaRef }}
                    steerRun={queueRun}
                    editLatest={editLatest}
                    place={place}
                    running={working}
                    people={people}
                    canSend={canSend && !denies && !moving}
                  />
                }
              />
            </ComposerDock>
          )}
        </section>
      </SharedThreadToolsContext.Provider>
    </TurnAnswersContext.Provider>
  );
}
