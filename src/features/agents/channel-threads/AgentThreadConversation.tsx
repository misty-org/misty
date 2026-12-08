import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { cn, ComposerDock, composerScrollClass, PaneLoading, ErrorState, notify } from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { useSpaceChatTyping, useSpacesStore, type SpaceMember } from "@/features/spaces";
import type { AgentProfile } from "@/shared/schemas";
import { useStableCallback } from "@/shared/hooks/use_stable_callback";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { useGlobalMistyAttachments } from "@/features/agents/conversations/composer/use_global_misty_attachments";
import { useCollaborationComposer } from "@/features/agents/plans/use_collaboration_composer";
import { usePermissionMode } from "@/features/agents/plans/permission_mode";
import { AgentConversationTranscript } from "@/features/agents/conversations/view/AgentConversationTranscript";
import { AgentConversationComposer } from "@/features/agents/conversations/view/AgentConversationComposer";
import { AgentTypingLine } from "@/features/agents/conversations/view/AgentTypingLine";
import {
  AgentComposeError,
  AgentReplyTarget,
} from "@/features/agents/conversations/view/AgentComposeNotices";
import { useFollowLatestMessage } from "@/features/agents/conversations/view/use_follow_latest_message";
import { replyPrompt } from "@/features/agents/conversations/view/reply_quote";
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
import { threadConversation, type ThreadPeople } from "./thread_conversation";
import { moveThreadFolder, sendThreadMessage, stopThreadTurn } from "./thread_runner";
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
import type { ThreadPlace } from "./thread_types";
import { turnEnded } from "./turn_reducer";
import "./thread_runtime";

const noMembers: SpaceMember[] = [];

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

export function AgentThreadConversation({
  place,
  agent,
  title,
  accountId,
  canSend,
  onCreateThread,
  composer,
}: {
  place: ThreadPlace;
  agent: AgentProfile;
  title: string;
  accountId: string;
  canSend: boolean;
  onCreateThread(text: string): void;
  composer?: (working: boolean) => ReactNode;
}) {
  const entry = useThreadStore((state) => state.threads[place.threadId]);
  const thread = useThreadStore((state) => rowIn(state, place.threadId));
  const members = useSpacesStore((state) => state.membersBySpace[place.spaceId]);
  const me = useUserStore((state) => state.me?.id || state.accountId || "");
  const myName = useUserStore((state) => state.me?.username || "");
  const [error, setError] = useState("");
  const [reply, setReply] = useState("");
  const [replyMine, setReplyMine] = useState(false);
  const [loadingOlder, setLoadingOlder] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const placeKey = `${place.channelId}:${place.threadId}`;
  const placeRef = useRef(place);
  placeRef.current = place;

  useEffect(() => {
    void loadThread(placeRef.current);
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

  const conversation = useMemo(
    () => (entry ? threadConversation(entry, thread, agent.id, title, people) : undefined),
    [entry, thread, agent.id, title, people],
  );

  const liveRunning = Boolean(
    entry && Object.values(entry.live).some((live) => !turnEnded(live.message)),
  );
  const working = Boolean(thread?.lease_user_id) || liveRunning;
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

  useFollowLatestMessage(scrollRef, conversation?.messages, working);

  const typing = useSpaceChatTyping({
    spaceId: place.spaceId,
    conversationId: place.channelId,
    threadId: place.threadId,
    currentUserId: me,
    members: members ?? noMembers,
  });
  const setDraft = (value: string | ((previous: string) => string)) => {
    const store = useMistyStore.getState();
    const next = typeof value === "function" ? value(store.query) : value;
    store.setQuery(next);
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

  const send = async (typed = useMistyStore.getState().query, quote = reply) => {
    const prompt = quote && typed.trim() ? replyPrompt(quote, typed) : typed;
    if (!prompt.trim() || !canSend) return;
    if (attachments.attachments.length) {
      setError("Files can't be sent to a shared thread yet.");
      return;
    }
    setDraft("");
    setReply("");
    setError("");
    try {
      await sendThreadMessage(placeRef.current, agent.id, prompt);
    } catch (reason) {
      setError(errorText(reason));
    }
  };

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
  const replyTo = useStableCallback((quote: string, mine: boolean) => {
    setReply(quote);
    setReplyMine(mine);
    textareaRef.current?.focus();
  });
  const older = async () => {
    if (loadingOlder || !entry?.hasOlder) return;
    setLoadingOlder(true);
    const scroller = scrollRef.current;
    const before = scroller?.scrollHeight ?? 0;
    try {
      await loadOlder(placeRef.current);
      requestAnimationFrame(() => {
        if (scroller) scroller.scrollTop += scroller.scrollHeight - before;
      });
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoadingOlder(false);
    }
  };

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
    <SharedThreadToolsContext.Provider value={tools}>
      <section
        className={conversationClass}
        data-empty={!conversation?.messages.length}
        aria-label={`${agent.name} thread`}
      >
        <div
          className={cn(
            "agent-conversation-scroll misty-scrollbar-flush misty-scrollbar-stable min-h-0 flex-1 overflow-auto overscroll-contain [overflow-anchor:none]",
            composerScrollClass,
          )}
          ref={scrollRef}
          onScroll={(event) => {
            if (event.currentTarget.scrollTop < 72) void older();
          }}
        >
          {loadingOlder ? <PaneLoading label="Loading older messages" inline /> : null}
          <AgentConversationTranscript
            view={{
              conversation,
              agent,
              working,
              onRetry: (prompt) => void send(prompt, ""),
              onEdit: editPrompt,
              onReply: replyTo,
            }}
            plan={collaboration.proposedPlan}
            planHistory={collaboration.state?.planHistory}
            onRunPlan={(prompt) => void send(prompt, "")}
            onKeepPlanning={() => textareaRef.current?.focus()}
            emptyContent={<ChatStart agent={agent} />}
            showCreate={false}
            onCreate={() => undefined}
          />
        </div>
        {composer ? (
          composer(working)
        ) : (
          <ComposerDock className="agent-compose-area">
            <AgentTypingLine
              conversation={conversation}
              agent={agent}
              working={working}
              people={typing.names.map((person) => person.name)}
            />
            <AgentComposeError error={error || null} dismiss={() => setError("")} />
            <AgentReplyTarget
              agentName={agent.name}
              reply={reply}
              mine={replyMine}
              cancel={() => setReply("")}
            />
            <AgentConversationComposer
              agent={agent}
              accountId={accountId}
              conversationId={place.threadId}
              setDraft={setDraft}
              textareaRef={textareaRef}
              attachments={attachments}
              collaboration={collaboration}
              permission={permission}
              working={working}
              send={() => void send()}
              reportError={setError}
              onStop={() => stopThreadTurn(placeRef.current)}
              placeholder={canSend ? undefined : "You can read this thread but not send to it"}
              status={<ThreadQueueRows place={place} running={working} people={people} />}
            />
          </ComposerDock>
        )}
      </section>
    </SharedThreadToolsContext.Provider>
  );
}
