import { withReplyQuote, splitReplyQuote } from "@misty/live/conversation/replyQuote";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import { isPlainSharedQuestion } from "@misty/live/spaces/sharedQuestions";
import {
  memberOf,
  type SharedTurn,
  type SharedTurnReaction,
  type SharedWorkspace,
} from "@misty/live/spaces/sharedWorkspaces";
import { MAX_CHAT_ATTACHMENTS } from "@misty/live/spaces/uploadLimits";
import { questionWaiting } from "@misty/agent-kit/turns/turnView";
import {
  ActionSheet,
  Button,
  ChannelReply,
  ComposerContext,
  EmptyState,
  FileKindMark,
  IconButton,
  KeyboardPage,
  keyboardDismissMode,
  MessageSheet,
  Notice,
  PageHeader,
  PaneLoading,
  Press,
  ReactionChip,
  Text,
  TypingLine,
  afterSheet,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Copy, CopyPlus, Plus, Reply, SmilePlus } from "lucide-react-native";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View } from "react-native";
import { EmojiChoice } from "@/features/spaces/chats/EmojiChoice";
import { Face } from "@/features/spaces/chats/Face";
import { kindOf, sizeText } from "@/features/library/kinds";
import { useAgents } from "@/state/agentStore";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { useDraftFiles } from "@/state/draftFiles";
import { useOnScreen } from "@/state/onScreen";
import { reasonOf } from "@/state/reason";
import { sharedTypingKey, useShared } from "@/state/sharedStore";
import { chatOrder, turnOfShared } from "@/state/sharedTurns";
import { useStore } from "@/state/store";
import { readTurn } from "@/state/turnReading";
import { say } from "@/features/settings/notices/passing";
import { DraftFiles, useFilePicks, useFilesOf } from "@/app/shell/DraftFiles";
import { MessageBox } from "@/app/shell/MessageBox";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { ApprovalAsk, QuestionAsk } from "@/features/build/Asks";
import { Closed } from "@/features/build/Closed";
import { Turn } from "@/features/build/Turn";
import { useFollowing } from "@/features/build/useFollowing";
import { CopySharedChatSheet } from "./CopySharedChatSheet";
import { nameTo, usePersonOf } from "./people";
import { SharedFaces } from "./SharedFaces";
import { SharedQueue } from "./SharedQueue";
import { Stopped } from "./Stopped";
import { useSharedWorkspace } from "./useShared";

/** One chat of a shared workspace. Everyone reads it, and whoever finished joining writes in it. */
export function SharedChatScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "SharedChat">) {
  const { spaceId, workspaceId, id } = route.params;
  const { workspace, loaded, problem } = useSharedWorkspace(spaceId, workspaceId);
  if (workspace)
    return (
      <Opened
        key={workspaceId}
        workspace={workspace}
        chatId={id}
        navigation={navigation}
        onStarted={(chatId) => navigation.setParams({ id: chatId })}
      />
    );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Chat" onBack={navigation.goBack} />
      {loaded ? (
        <EmptyState
          title="This workspace isn’t available"
          line="It was removed, or you aren’t in its Space anymore."
        />
      ) : (
        <PaneLoading
          label="Opening the chat"
          problem={problem}
          onRetry={() => void useShared.getState().load(spaceId)}
        />
      )}
    </View>
  );
}

const noTurns: SharedTurn[] = [];
const noReactions: SharedTurnReaction[] = [];
const noTyping: Record<string, number> = {};
const TYPING_REFRESH_MS = 2_500;
const TYPING_IDLE_MS = 3_000;

function formatTypingNames(names: readonly string[]): string | undefined {
  if (!names.length) return undefined;
  if (names.length === 1) return `${names[0]} is typing…`;
  if (names.length === 2) return `${names[0]} and ${names[1]} are typing…`;
  return `${names[0]}, ${names[1]} and ${names.length - 2} others are typing…`;
}

function SharedChatComposerBox({
  draft,
  prompt,
  files,
  doing,
  replying,
  onClearReply,
  onAddFiles,
  onNoteTyping,
  onSend,
  onStop,
}: {
  draft: string;
  prompt: string;
  files: ReturnType<typeof useFilesOf>;
  doing: string | undefined;
  replying: { turnId: string; author: string; quote: string } | undefined;
  onClearReply: () => void;
  onAddFiles: () => void;
  onNoteTyping: (text: string) => void;
  onSend: (text: string) => void;
  onStop?: () => void;
}) {
  const text = useAgents((state) => state.drafts[draft] ?? "");
  const { write } = useAgents.getState();
  return (
    <MessageBox
      value={text}
      onChangeText={(next) => {
        write(draft, next);
        onNoteTyping(next);
      }}
      prompt={prompt}
      ready={files.some((file) => file.state === "ready")}
      held={Boolean(doing) || files.some((file) => file.state !== "ready")}
      leading={<IconButton label="Add" icon={Plus} onPress={onAddFiles} />}
      context={
        <>
          {replying ? (
            <ComposerContext
              label={`Replying to ${replying.author}`}
              text={replying.quote}
              onCancel={onClearReply}
            />
          ) : null}
          <DraftFiles draft={draft} />
        </>
      }
      onSend={() => onSend(text)}
      onStop={onStop}
    />
  );
}

function Opened({
  workspace,
  chatId,
  navigation,
  onStarted,
}: {
  workspace: SharedWorkspace;
  chatId?: string;
  navigation: PagesNavigation;
  onStarted: (chatId: string) => void;
}) {
  const { id: workspaceId, space_id: spaceId } = workspace;
  const chat = useShared((state) => state.chats[workspaceId]?.find((item) => item.id === chatId));
  const read = useShared((state) => (chatId ? state.turns[chatId] : undefined));
  const unread = useShared((state) => (chatId ? state.problems[chatId] : undefined));
  const queue = useShared((state) => state.queue[workspaceId]) ?? noTurns;
  const reactionsByTurn = useShared((state) => state.reactions);
  const typingKey = sharedTypingKey(workspaceId, chatId ?? "");
  const typingByUser = useShared((state) => state.typing[typingKey] ?? noTyping);
  const {
    loadTurns,
    loadOlder,
    loadReactions,
    toggleReaction,
    sendTyping,
    ask,
    cancel,
    answerTurn,
    answerTeammateQuestion,
  } = useShared.getState();
  const computers = useStore((state) => state.computers);
  const personOf = usePersonOf();
  const { doing, problem, run } = useDoing();
  const [older, setOlder] = useState(false);
  const [copyOpen, setCopyOpen] = useState(false);
  const [addingFiles, setAddingFiles] = useState(false);
  const [replying, setReplying] = useState<{ turnId: string; author: string; quote: string }>();
  const [heldTurn, setHeldTurn] = useState<SharedTurn>();
  const [typingNow, setTypingNow] = useState(() => Date.now());

  useOnScreen("shared chat", chatId);
  useEffect(() => {
    if (!chatId) return;
    void loadTurns(spaceId, workspaceId, chatId);
    void loadReactions(spaceId, workspaceId, chatId);
  }, [chatId, loadReactions, loadTurns, spaceId, workspaceId]);

  useEffect(() => {
    const expiries = Object.values(typingByUser).filter((expiresAt) => expiresAt > Date.now());
    if (!expiries.length) return;
    const delay = Math.max(20, Math.min(...expiries) - Date.now() + 20);
    const timer = setTimeout(() => setTypingNow(Date.now()), delay);
    return () => clearTimeout(timer);
  }, [typingByUser]);

  const typingNames = useMemo(
    () =>
      Object.entries(typingByUser)
        .filter(([uid, expiresAt]) => uid !== me && expiresAt > typingNow)
        .map(([uid]) => personOf(uid).name),
    [personOf, typingByUser, typingNow],
  );
  const typingLabel = formatTypingNames(typingNames);

  // Debounced ephemeral typing heartbeat.
  const typingActiveRef = useRef(false);
  const lastTypingSentRef = useRef(0);
  const typingStopRef = useRef<ReturnType<typeof setTimeout>>(undefined);
  const stopTyping = useCallback(() => {
    clearTimeout(typingStopRef.current);
    typingStopRef.current = undefined;
    if (!typingActiveRef.current) return;
    typingActiveRef.current = false;
    void sendTyping(workspace, chatId ?? "", false);
  }, [chatId, sendTyping, workspace]);
  const noteTyping = useCallback(
    (next: string) => {
      if (!next.trim()) return stopTyping();
      const now = Date.now();
      if (!typingActiveRef.current || now - lastTypingSentRef.current >= TYPING_REFRESH_MS) {
        typingActiveRef.current = true;
        lastTypingSentRef.current = now;
        void sendTyping(workspace, chatId ?? "", true);
      }
      clearTimeout(typingStopRef.current);
      typingStopRef.current = setTimeout(stopTyping, TYPING_IDLE_MS);
    },
    [chatId, sendTyping, stopTyping, workspace],
  );
  useEffect(() => stopTyping, [stopTyping]);

  const turns = useMemo(() => chatOrder(read?.turns ?? []), [read]);
  const turnsById = useMemo(() => new Map(turns.map((item) => [item.id, item])), [turns]);
  const following = useFollowing(`${turns.length}:${read?.change ?? 0}`);
  const mine = memberOf(workspace, me);
  const archived = Boolean(workspace.archived_at);
  const running = queue.find((turn) => turn.state === "running");
  const activeTurn =
    turns.find((turn) => turn.state === "running") ??
    (running?.chat_id === chatId ? running : undefined);
  const myRunning = activeTurn && activeTurn.user_id === me ? activeTurn : undefined;
  const teammateRunning = activeTurn && activeTurn.user_id !== me ? activeTurn : undefined;
  const activeReading = myRunning
    ? readTurn(turnOfShared(myRunning, personOf(myRunning.user_id).name))
    : teammateRunning
      ? readTurn(turnOfShared(teammateRunning, personOf(teammateRunning.user_id).name))
      : undefined;
  const approval = myRunning && activeReading?.live ? activeReading.body.approvals[0] : undefined;
  const question =
    myRunning && activeReading?.live
      ? activeReading.view?.questions.find(questionWaiting)
      : undefined;
  const senderMember = teammateRunning ? memberOf(workspace, teammateRunning.user_id) : undefined;
  const teammateQuestion =
    teammateRunning && senderMember?.allow_teammate_answers && activeReading?.live
      ? activeReading.view?.questions.find((item) => isPlainSharedQuestion(item))
      : undefined;
  const turnComputer = myRunning
    ? computers.find((item) => item.id === myRunning.device_id)
    : undefined;
  const turnComputerName = turnComputer?.name ?? mine?.device_name ?? "Your computer";
  const unreachable =
    myRunning && !turnComputer?.online
      ? `${turnComputerName} is asleep or offline. You can answer when it’s back.`
      : undefined;
  const teammateUnreachable =
    teammateRunning && !senderMember?.online ? "The sender’s computer is offline." : undefined;
  const askPanel =
    myRunning && approval ? (
      <ApprovalAsk
        key={approval.requestId}
        item={approval}
        unreachable={unreachable}
        onAnswer={(said) => answerTurn(workspace, myRunning, approval.requestId, said)}
      />
    ) : myRunning && question ? (
      <QuestionAsk
        key={question.requestId}
        item={question}
        engine={myRunning.engine_id || workspace.engine_id}
        hint={
          mine?.allow_teammate_answers && isPlainSharedQuestion(question)
            ? "Teammates can also answer this question"
            : undefined
        }
        unreachable={unreachable}
        onAnswer={(said) => answerTurn(workspace, myRunning, question.requestId, said)}
      />
    ) : teammateRunning && teammateQuestion ? (
      <QuestionAsk
        key={teammateQuestion.requestId}
        item={teammateQuestion}
        engine={teammateRunning.engine_id || workspace.engine_id}
        allowSkip={false}
        hint="Open to teammates"
        unreachable={teammateUnreachable}
        onAnswer={async (said) => {
          if (said.kind !== "input" || !said.answer || typeof said.answer !== "object") {
            throw new Error("Enter an answer first.");
          }
          await answerTeammateQuestion(
            workspace,
            teammateRunning,
            teammateQuestion.requestId,
            said.answer as Record<string, string | string[]>,
          );
        }}
      />
    ) : null;
  const agent = engineName(workspace.engine_id);

  const draft = `shared:${chatId ?? workspaceId}`;
  const { write } = useAgents.getState();
  const files = useFilesOf(draft);
  const spacePlace = useMemo(() => ({ spaceId, conversationId: "" }), [spaceId]);
  const picks = useFilePicks(draft, MAX_CHAT_ATTACHMENTS, spacePlace);

  const replyTo = (turn: SharedTurn, excerpt?: string) => {
    const clean = (excerpt ?? splitReplyQuote(turn.text).body).replace(/\s+/g, " ").trim();
    if (!clean) return;
    setReplying({ turnId: turn.id, author: nameTo(personOf(turn.user_id)), quote: clean });
  };

  const send = (text: string) => {
    const readyAttachments = files.flatMap((file) =>
      file.space?.attachment ? [file.space.attachment] : [],
    );
    const hasFiles = readyAttachments.length > 0;
    const baseText =
      text.trim() ||
      (hasFiles ? `Look at the attached ${readyAttachments.length === 1 ? "file" : "files"}.` : "");
    if (!baseText || doing || files.some((file) => file.state !== "ready")) return;
    const outgoing = replying ? withReplyQuote(replying.quote, baseText) : baseText;
    const replyTarget = replying;
    const stagedFiles = [...files];
    stopTyping();
    following.follow();
    write(draft, "");
    useDraftFiles.getState().put(draft, []);
    setReplying(undefined);
    void run("send", async () => {
      try {
        const to = await ask(workspace, chatId, outgoing, {
          attachmentIds: readyAttachments.map((item) => item.id),
          replyToTurnId: replyTarget?.turnId,
        });
        if (to === chatId) return;
        onStarted(to);
        void loadTurns(spaceId, workspaceId, to);
        void loadReactions(spaceId, workspaceId, to);
      } catch (reason) {
        write(draft, [baseText, useAgents.getState().drafts[draft]].filter(Boolean).join("\n\n"));
        if (stagedFiles.length) useDraftFiles.getState().put(draft, stagedFiles);
        if (replyTarget) setReplying(replyTarget);
        throw reason;
      }
    });
  };

  const showEarlier = () => {
    if (!chatId) return;
    setOlder(true);
    following.hold();
    void run("older", () => loadOlder(spaceId, workspaceId, chatId)).finally(() => setOlder(false));
  };
  const openWorkspace = () => navigation.popTo("SharedWorkspace", { spaceId, id: workspaceId });
  const queued = queue.some((turn) => turn.state === "queued");
  const prompt =
    running || queued ? `Message ${agent}. It runs when it is its turn` : `Message ${agent}`;
  const reactTo = (turnId: string, emoji: string) => {
    void toggleReaction(workspace, turnId, emoji).catch((reason: unknown) =>
      say({ id: `shared:react:${turnId}`, tone: "error", message: reasonOf(reason) }),
    );
  };

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={chat?.title || "New chat"}
        line={
          running
            ? `Runs for ${running.user_id === me ? "you" : personOf(running.user_id).name}`
            : workspace.name
        }
        onBack={navigation.goBack}
        onPress={openWorkspace}
        actions={
          <>
            <IconButton
              label="Copy to personal chat"
              icon={CopyPlus}
              onPress={() => setCopyOpen(true)}
            />
            <SharedFaces workspace={workspace} size="sm" />
          </>
        }
      />
      <KeyboardPage
        reading
        foot={
          <View className="gap-2">
            <TypingLine label={typingLabel} />
            {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
            {picks.problem ? (
              <Notice tone="error" message={picks.problem} className="mx-3" />
            ) : null}
            <Stopped workspace={workspace} />
            <SharedQueue
              workspace={workspace}
              chatId={chatId}
              onShowChat={(to) => navigation.push("SharedChat", { spaceId, workspaceId, id: to })}
            />
            {askPanel ??
              (archived ? (
                <Closed line="This workspace is archived. You can still read it." />
              ) : mine?.ready ? (
                <SharedChatComposerBox
                  draft={draft}
                  prompt={prompt}
                  files={files}
                  doing={doing}
                  replying={replying}
                  onClearReply={() => setReplying(undefined)}
                  onAddFiles={() => setAddingFiles(true)}
                  onNoteTyping={noteTyping}
                  onSend={send}
                  onStop={
                    running
                      ? () => void run("stop", () => cancel(workspace, running.id))
                      : undefined
                  }
                />
              ) : (
                <Closed
                  line={
                    mine?.device_id
                      ? `Finish joining on ${mine.device_name || "your computer"} to send messages. Until then you can read along.`
                      : "Join this workspace to send messages. Until then you can read along."
                  }
                  action={{ label: mine ? "What is left" : "Join", onPress: openWorkspace }}
                />
              ))}
          </View>
        }
      >
        {chatId && !read ? (
          <PaneLoading
            label="Loading the chat"
            problem={unread}
            onRetry={() => void loadTurns(spaceId, workspaceId, chatId)}
          />
        ) : !turns.length ? (
          <EmptyState
            title={workspace.name}
            line="Everyone in the Space can read what is said here. Each message runs on its sender’s own computer."
          />
        ) : (
          <ScrollView
            {...following.props}
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center gap-6 px-4 py-4"
            keyboardDismissMode={keyboardDismissMode}
            keyboardShouldPersistTaps="handled"
          >
            {read?.hasOlder ? (
              <Button
                variant="quiet"
                label="Show earlier messages"
                className="self-center"
                busy={older}
                onPress={showEarlier}
              />
            ) : null}
            {turns.map((turn) => {
              const person = personOf(turn.user_id);
              const reactions = reactionsByTurn[turn.id] ?? noReactions;
              const repliedTurn = turn.reply_to_turn_id
                ? turnsById.get(turn.reply_to_turn_id)
                : undefined;
              const repliedPerson = repliedTurn ? personOf(repliedTurn.user_id) : undefined;
              return (
                <View key={turn.id} className="gap-2">
                  <View className="flex-row items-center justify-end gap-2">
                    <Text size="meta" tone="muted">
                      {nameTo(person)}
                    </Text>
                    <Face person={person} size="xs" />
                  </View>
                  {repliedTurn && repliedPerson ? (
                    <ChannelReply
                      avatar={<Face person={repliedPerson} size="xs" />}
                      name={nameTo(repliedPerson)}
                      text={splitReplyQuote(repliedTurn.text).body || repliedTurn.text}
                    />
                  ) : null}
                  <Turn
                    turn={turnOfShared(turn, person.name)}
                    viewerId={me}
                    nameOf={(uid) => personOf(uid).name}
                    onQuote={
                      mine?.ready && !archived ? (quoted) => replyTo(turn, quoted) : undefined
                    }
                  />
                  {turn.attachments?.length ? (
                    <View className="gap-1.5">
                      {turn.attachments.map((file) => (
                        <Press
                          key={file.id || file.name}
                          scrolls
                          className="flex-row items-center gap-2 rounded-lg bg-charcoal-hover px-3 py-2"
                          onPress={() =>
                            file.id &&
                            navigation.navigate("Attachment", {
                              id: file.id,
                              spaceId,
                              name: file.name,
                              size: file.size,
                            })
                          }
                        >
                          <FileKindMark bare kind={kindOf(file.name)} />
                          <Text oneLine size="meta" className="min-w-0 flex-1">
                            {file.name}
                          </Text>
                          {file.size > 0 ? (
                            <Text size="caption" tone="muted">
                              {sizeText(file.size)}
                            </Text>
                          ) : null}
                        </Press>
                      ))}
                    </View>
                  ) : null}
                  <View className="flex-row flex-wrap items-center gap-1">
                    {reactions.map((item) => (
                      <ReactionChip
                        key={item.emoji}
                        emoji={item.emoji}
                        count={item.count}
                        mine={Boolean(item.reacted_by_me || item.user_ids.includes(me))}
                        onToggle={() => reactTo(turn.id, item.emoji)}
                      />
                    ))}
                    {!archived ? (
                      <IconButton
                        label="Add reaction"
                        icon={SmilePlus}
                        onPress={() => setHeldTurn(turn)}
                      />
                    ) : null}
                  </View>
                </View>
              );
            })}
          </ScrollView>
        )}
      </KeyboardPage>
      <CopySharedChatSheet
        open={copyOpen}
        workspace={workspace}
        chat={chat}
        turns={turns}
        onClose={() => setCopyOpen(false)}
        onCopied={(conversationId) => navigation.navigate("Conversation", { id: conversationId })}
      />
      <ActionSheet
        open={addingFiles}
        onClose={() => setAddingFiles(false)}
        label="Add"
        rows={picks.rows}
      />
      <MessageSheet
        open={Boolean(heldTurn)}
        onClose={() => setHeldTurn(undefined)}
        onReact={archived ? undefined : (emoji) => heldTurn && reactTo(heldTurn.id, emoji)}
        emojiPanel={(onPick) => <EmojiChoice onPick={onPick} />}
        tools={
          heldTurn
            ? [
                ...(mine?.ready && !archived
                  ? [
                      {
                        id: "reply",
                        label: "Reply",
                        icon: Reply,
                        onSelect: () => afterSheet(() => replyTo(heldTurn)),
                      },
                    ]
                  : []),
                {
                  id: "copy",
                  label: "Copy message",
                  icon: Copy,
                  onSelect: () => void Clipboard.setStringAsync(heldTurn.text),
                },
              ]
            : []
        }
      />
    </View>
  );
}
