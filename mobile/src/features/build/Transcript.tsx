import { expandWorkflowSkillPrompt } from "@misty/agent-kit/composer/workflowSkills";
import { detectChatDeviceMarkers } from "@misty/live/conversation/deviceMarkers";
import { withReplyQuote } from "@misty/live/conversation/replyQuote";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import type { ConversationTurn } from "@misty/live/conversation/savedTurns";
import type { PlanAnswer, RequestAnswer } from "@misty/agent-kit/host/hostTypes";
import type { QueuedMessage } from "@misty/agent-kit/host/queuedMessages";
import { planTitle } from "@misty/agent-kit/plans/planReview";
import {
  canShareBuildChat,
  formatViewerNames,
  type SharedBuildChatViewer,
} from "@misty/live/spaces/sharedBuildChats";
import { planWaiting, questionWaiting } from "@misty/agent-kit/turns/turnView";
import {
  afterSheet,
  BottomSheet,
  Button,
  ComposerContext,
  EmptyState,
  IconButton,
  KeyboardPage,
  Notice,
  OptionRow,
  PageHeader,
  PaneLoading,
  Text,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import { Ellipsis, FileDiff } from "lucide-react-native";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ScrollView, View, type TextInputInstance } from "react-native";
import { useAgents, useAgentSettings } from "@/state/agentStore";
import { currentSpaceId } from "@/state/chatStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { fileOfSent, useDraftFiles } from "@/state/draftFiles";
import { useOnScreen } from "@/state/onScreen";
import { useSharedBuildChats } from "@/state/sharedBuildChatsStore";
import { useTogether } from "@/state/sharedBuildWork";
import { usePlace, useStore, type Message } from "@/state/store";
import { readTurn } from "@/state/turnReading";
import type { Conversation } from "@/state/types";
import {
  filesOfUnsent,
  removeUnsent,
  retryUnsent,
  textOfUnsent,
  useUnsentOf,
  type Unsent,
} from "@/state/unsentStore";
import { SharedBuildHistory } from "@/shared/SharedBuildFoot";
import type { PagesNavigation } from "@/app/shell/pages";
import { KeptWorkspace } from "@/features/build/workspaces/KeptWorkspace";
import { ApprovalAsk, QuestionAsk } from "./Asks";
import { DeviceSheet } from "./composer/DeviceSheet";
import { WorkComposer } from "./composer/WorkComposer";
import { ConversationMenu, type ConversationStep } from "./ConversationMenu";
import { FindInConversation } from "./FindInConversation";
import { ForceStop } from "./ForceStop";
import { ForkConversationSheet } from "./ForkConversationSheet";
import { Turn } from "./Turn";
import { UnsentMessage } from "./UnsentMessage";
import { useFollowing } from "./useFollowing";
import { WaitingMessage } from "./WaitingMessage";

const shownAtOnce = 20;
const wordsOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

/** How a Bot's chat differs from an agent's: no computer to pick, no workspace, and its own way to send and stop. */
export type BotLook = {
  name: string;
  header: ReactNode;
  /** What is said before anything was. */
  intro: string;
  /** Takes the message box's place while nothing can be written. */
  closed?: ReactNode;
  /** What waits its turn, over the message box. */
  next?: ReactNode;
  /** What a turn left behind, right after it. */
  after: (runId: string) => ReactNode;
  send: (message: Message) => Promise<void>;
  /** Left out while nothing works. */
  onStop?: () => Promise<void>;
  /** What is found in it, and going there. */
  finding: boolean;
  onFound: () => void;
};

/** Who can work in a chat and who can only read it. */
function sharedWords(viewers: readonly SharedBuildChatViewer[]) {
  const workers = viewers.filter((viewer) => viewer.level === "work");
  const readers = viewers.filter((viewer) => viewer.level !== "work");
  return [
    workers.length ? `${formatViewerNames(workers)} can work here` : "",
    readers.length ? `Shared view-only with ${formatViewerNames(readers)}` : "",
  ]
    .filter(Boolean)
    .join(" · ");
}

/** A conversation as it is read and written: its turns, what waits, and the message box. */
export function Transcript({
  conversation,
  navigation,
  ask: asks,
  bot,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
  /** What Misty itself has to ask, before anything else. */ ask?: ReactNode;
  bot?: BotLook;
}) {
  const { id, turns, queued } = conversation;
  const { workspace, computer } = usePlace(conversation);
  const kept = Boolean(workspace?.leftSpace);
  const {
    load,
    loadOlder,
    answer,
    send,
    unsend,
    moveWaitingToDevice,
    steerWaiting,
    reorder,
    stop,
  } = useStore.getState();
  const trustedDevices = useDeviceTrust((state) => state.devices);
  /** The run that was asked to stop and hasn't yet, and whether its process is being ended. */
  const [stopping, setStopping] = useState<{ runId: string; forced?: boolean }>();

  const input = useRef<TextInputInstance>(null);
  const [shown, setShown] = useState(shownAtOnce);
  const [older, setOlder] = useState(false);
  const [step, setStep] = useState<ConversationStep>();
  const [finding, setFinding] = useState(false);
  const places = useRef(new Map<string, number>());
  const [problem, setProblem] = useState<string>();
  const [deciding, setDeciding] = useState(false);
  const [changing, setChanging] = useState(false);
  const [reassigningMessage, setReassigningMessage] = useState<QueuedMessage | null>(null);
  const [forkTurn, setForkTurn] = useState<ConversationTurn | null>(null);
  const [switchPrompt, setSwitchPrompt] = useState<string | null>(null);
  const agentSettings = useAgentSettings(
    id,
    (!bot && computer?.id) || "",
    conversation.engine_id,
    id,
  );
  const canShare =
    !bot &&
    canShareBuildChat({
      id: conversation.id,
      workspaceId: conversation.workspace_id,
      startedBy: conversation.started_by,
      archived: Boolean(conversation.archived_at),
    });
  const shareState = useSharedBuildChats((state) =>
    canShare ? state.shareBySession[id] : undefined,
  );
  const { together } = useTogether(id, Boolean(shareState?.shared), false);

  useOnScreen("conversation", id);
  useEffect(() => void load(id), [id, load]);
  useEffect(() => {
    if (canShare)
      void useSharedBuildChats
        .getState()
        .loadShare(id)
        .catch(() => undefined);
  }, [canShare, id]);

  const last = turns.at(-1);
  // The server can have one already while its answer never came.
  const unsent = useUnsentOf(id).filter(
    (item) => !queued.some((message) => message.id === item.id),
  );
  const following = useFollowing(
    `${turns.length}:${last?.nextSeq ?? 0}:${queued.length}:${unsent.length}`,
  );
  const reading = last && readTurn(last);
  const live = Boolean(reading?.live);
  const name = computer?.name ?? "Its computer";
  const asleep = !computer?.online;
  const approval = live ? reading?.body.approvals[0] : undefined;
  const question = live ? reading?.view?.questions.find(questionWaiting) : undefined;
  const plan = live && planWaiting(reading?.view?.plan) ? reading?.view?.plan : undefined;
  const review = plan?.review.state === "waiting" ? plan.review.requestId : undefined;
  const unreachable = asleep
    ? `${name} is asleep or offline. You can answer when it’s back.`
    : undefined;

  const attempt = useCallback(async (work: () => Promise<void>) => {
    setProblem(undefined);
    try {
      await work();
      return true;
    } catch (reason) {
      setProblem(wordsOf(reason));
      return false;
    }
  }, []);

  const expandPrompt = useCallback(
    (raw: string) =>
      expandWorkflowSkillPrompt(raw, {
        spaceId: workspace?.spaceId || currentSpaceId() || undefined,
        branch: conversation.branch,
      }),
    [conversation.branch, workspace?.spaceId],
  );

  const tellBot = bot?.send;
  const again = useCallback(
    (prompt: string) =>
      void attempt(() =>
        tellBot ? tellBot({ text: prompt }) : send(id, { text: expandPrompt(prompt) }),
      ),
    [attempt, expandPrompt, id, send, tellBot],
  );

  const openFile = useCallback(
    (runId: string, path: string) =>
      navigation.navigate("Diff", { conversationId: id, runId, path }),
    [id, navigation],
  );
  const openChanges = useCallback(
    () => navigation.navigate("Changes", { workspaceId: conversation.workspace_id }),
    [conversation.workspace_id, navigation],
  );
  const say = (requestId: string) => (said: RequestAnswer) =>
    answer(id, last?.run.id ?? "", requestId, said);

  const decide = async (requestId: string, planAnswer: PlanAnswer) => {
    setDeciding(true);
    const sent = await attempt(() => say(requestId)({ kind: "plan", answer: planAnswer }));
    setDeciding(false);
    return sent;
  };

  const submit = async (message: Message) => {
    following.follow();
    if (!changing || !review) {
      return (await attempt(() =>
        bot ? bot.send(message) : send(id, { ...message, text: expandPrompt(message.text) }),
      ))
        ? id
        : undefined;
    }
    const sent = await decide(review, { plan: "keep_planning", note: message.text });
    if (sent) setChanging(false);
    return sent ? id : undefined;
  };

  const edit = (message: QueuedMessage) =>
    void attempt(async () => {
      await unsend(id, message.id);
      const { drafts, write } = useAgents.getState();
      write(id, [message.text, drafts[id]].filter(Boolean).join("\n\n"));
      const { byDraft, put } = useDraftFiles.getState();
      put(id, [...message.attachments.map(fileOfSent), ...(byDraft[id] ?? [])]);
      afterSheet(() => input.current?.focus());
    });

  const editUnsent = (item: Unsent) => {
    removeUnsent(item.id);
    const { drafts, write } = useAgents.getState();
    write(id, [textOfUnsent(item), drafts[id]].filter(Boolean).join("\n\n"));
    const { byDraft, put } = useDraftFiles.getState();
    put(id, [...filesOfUnsent(item).map(fileOfSent), ...(byDraft[id] ?? [])]);
    afterSheet(() => input.current?.focus());
  };

  const waiting = queued
    .filter((message) => message.state === "waiting")
    .map((message) => message.id);
  const swap = (at: number, to: number) => {
    const other = waiting[to];
    const moved = waiting[at];
    if (at < 0 || !other || !moved) return undefined;
    return () => void attempt(() => reorder(id, waiting.with(at, other).with(to, moved)));
  };

  const toFront = (at: number) => {
    const moved = waiting[at];
    // For the second one, moving up is the same.
    return at > 1 && moved
      ? () =>
          void attempt(() => reorder(id, [moved, ...waiting.filter((other) => other !== moved)]))
      : undefined;
  };

  const showEarlier = async () => {
    if (turns.length <= shown) {
      setOlder(true);
      const read = await attempt(() => loadOlder(id));
      setOlder(false);
      if (!read) return;
    }
    following.hold();
    setShown((now) => now + shownAtOnce);
  };
  const goTo = (runId: string) => {
    const at = turns.findIndex((turn) => turn.run.id === runId);
    if (at < 0) return;
    following.leave();
    setShown((now) => Math.max(now, turns.length - at));
    // Turns that weren't drawn yet are given a moment to find their place.
    setTimeout(
      () => following.scrollTo((places.current.get(runId) ?? 0) - 12),
      turns.length - at > shown ? 400 : 60,
    );
  };

  const running = live ? last?.run.id : undefined;
  const asked = running && stopping?.runId === running ? stopping : undefined;
  const handleStop = () =>
    void attempt(async () => {
      await (bot?.onStop ? bot.onStop() : stop(id));
      if (running) setStopping({ runId: running });
    });
  const force = async () => {
    await stop(id, true);
    if (running) setStopping({ runId: running, forced: true });
  };
  // Nothing says it stopped until its computer does.
  const stopNotice =
    reading?.view?.unresponsive && !asked?.forced ? (
      <ForceStop agent={bot?.name ?? engineName(conversation.engine_id)} onForce={force} />
    ) : asked ? (
      <Notice
        message={
          asleep
            ? `Stopping when ${name} answers`
            : asked.forced
              ? `Force stopping on ${name}`
              : "Stopping"
        }
        action={
          asleep || asked.forced
            ? undefined
            : { label: "Force stop", onPress: () => void attempt(force) }
        }
        className="mx-3"
      />
    ) : null;
  const markers = detectChatDeviceMarkers(
    turns,
    (device) => trustedDevices.find((item) => item.device_id === device)?.name || device,
  );
  const moved =
    markers.markerText ??
    (markers.offlineBranchDevice
      ? `Continued offline on ${markers.offlineBranchDevice}`
      : undefined);
  const quote = useCallback(
    (text: string) => {
      const { drafts, write } = useAgents.getState();
      write(id, withReplyQuote(text, drafts[id] ?? ""));
      afterSheet(() => input.current?.focus());
    },
    [id],
  );

  const ask =
    (bot ? undefined : asks) ??
    (approval ? (
      <ApprovalAsk
        key={approval.requestId}
        item={approval}
        unreachable={unreachable}
        onAnswer={say(approval.requestId)}
      />
    ) : question ? (
      <QuestionAsk
        key={question.requestId}
        item={question}
        engine={conversation.engine_id}
        unreachable={unreachable}
        onAnswer={say(question.requestId)}
      />
    ) : null);

  return (
    <>
      {bot?.header ?? (
        <PageHeader
          title={conversation.title}
          line={[workspace?.name, conversation.branch, computer?.name].filter(Boolean).join(" · ")}
          onBack={navigation.goBack}
          onPress={() => navigation.navigate("Overview", { id })}
          actions={
            <>
              {kept ? null : (
                <IconButton
                  label="Changes in the workspace"
                  icon={FileDiff}
                  onPress={() =>
                    navigation.navigate("Changes", { workspaceId: conversation.workspace_id })
                  }
                />
              )}
              <IconButton
                label="Conversation actions"
                icon={Ellipsis}
                onPress={() => setStep("menu")}
              />
            </>
          }
        />
      )}
      <KeyboardPage
        reading
        foot={
          <View className="gap-2">
            {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
            {stopNotice}
            {bot ? asks : null}
            {bot?.next}
            {ask ??
              bot?.closed ??
              (workspace?.leftSpace ? (
                <KeptWorkspace workspace={workspace} className="mx-3" />
              ) : (
                <>
                  {asleep && !bot ? (
                    <Text size="meta" tone="muted" className="px-5">
                      {`${name} is asleep or offline. What you send waits for it.`}
                    </Text>
                  ) : null}
                  <WorkComposer
                    key={changing ? "plan" : "message"}
                    draft={changing ? `${id}/plan` : id}
                    conversationId={id}
                    computer={computer}
                    engine={conversation.engine_id}
                    workspaceId={conversation.workspace_id}
                    bot={Boolean(bot)}
                    plain={changing}
                    autoFocus={changing}
                    inputRef={input}
                    prompt={
                      changing
                        ? "What should change?"
                        : bot
                          ? live
                            ? `${bot.name} reads this when it is done`
                            : `Message ${bot.name}`
                          : turns.length
                            ? "Reply"
                            : "What should it do?"
                    }
                    context={
                      changing && plan ? (
                        <ComposerContext
                          label="Changes to"
                          text={planTitle(plan.markdown)}
                          onCancel={() => setChanging(false)}
                        />
                      ) : undefined
                    }
                    onStop={(bot ? bot.onStop : live && !asleep) ? handleStop : undefined}
                    onSend={submit}
                  />
                </>
              ))}
          </View>
        }
      >
        {shareState?.shared ? (
          <Notice
            message={`${sharedWords(shareState.viewers)}${shareState.space_name ? ` in ${shareState.space_name}` : ""}`}
            action={{ label: "Manage", onPress: () => setStep("share") }}
            className="mx-3 mt-2"
          />
        ) : null}
        {!conversation.loaded && !unsent.length && (conversation.problem || !turns.length) ? (
          <PaneLoading
            label="Loading the conversation"
            problem={conversation.problem}
            onRetry={() => void load(id)}
          />
        ) : !turns.length && !unsent.length && (bot || !queued.length) ? (
          <EmptyState title={bot?.name ?? "Nothing here yet"} line={bot?.intro} />
        ) : (
          <ScrollView
            {...following.props}
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center gap-6 px-4 py-4"
            keyboardDismissMode={keyboardDismissMode}
            keyboardShouldPersistTaps="handled"
          >
            <SharedBuildHistory together={together} />
            {turns.length > shown || conversation.earlier ? (
              <Button
                variant="quiet"
                label="Show earlier messages"
                className="self-center"
                busy={older}
                onPress={() => void showEarlier()}
              />
            ) : null}
            {turns.slice(-shown).map((turn) => {
              const newest = turn === last;
              return (
                <View
                  key={turn.run.id}
                  className="gap-4"
                  onLayout={({ nativeEvent }) =>
                    void places.current.set(turn.run.id, nativeEvent.layout.y)
                  }
                >
                  <Turn
                    turn={turn}
                    onFile={bot ? undefined : openFile}
                    paused={
                      newest && asleep && live && !ask && !plan
                        ? `Waiting for ${name} to come back`
                        : undefined
                    }
                    onRetry={
                      newest && !live && !queued.length && !kept && !bot?.closed ? again : undefined
                    }
                    onSwitchModel={
                      newest &&
                      !live &&
                      !queued.length &&
                      !kept &&
                      !bot &&
                      !asleep &&
                      conversation.engine_id !== "gemini" &&
                      agentSettings.model.list.length > 1
                        ? setSwitchPrompt
                        : undefined
                    }
                    onQuote={kept || bot?.closed ? undefined : quote}
                    onFork={bot || kept ? undefined : () => setForkTurn(turn)}
                    onReview={bot || kept ? undefined : openChanges}
                    workspaceId={bot ? undefined : conversation.workspace_id}
                    plan={
                      newest && review && !asleep
                        ? {
                            busy: deciding,
                            onApprove: () => void decide(review, { plan: "approve" }),
                            onChange: () => setChanging(true),
                            onEdit: (note) => decide(review, { plan: "keep_planning", note }),
                          }
                        : undefined
                    }
                  />
                  {bot?.after(turn.run.id)}
                </View>
              );
            })}
            {moved && !bot ? (
              <Text size="meta" tone="muted" className="text-center">
                {moved}
              </Text>
            ) : null}
            {(bot ? [] : queued).map((message) => {
              const at = waiting.indexOf(message.id);
              return (
                <WaitingMessage
                  key={message.id}
                  message={message}
                  computer={name}
                  working={live && !asleep}
                  onSendNow={
                    live && !asleep && !message.attachments.length
                      ? () => void attempt(() => steerWaiting(id, message.id))
                      : undefined
                  }
                  onChooseDevice={() => setReassigningMessage(message)}
                  onMove={{ front: toFront(at), up: swap(at, at - 1), down: swap(at, at + 1) }}
                  onEdit={() => edit(message)}
                  onCancel={() => void attempt(() => unsend(id, message.id))}
                />
              );
            })}
            {unsent.map((item) => (
              <UnsentMessage
                key={item.id}
                item={item}
                onAgain={() => {
                  retryUnsent(item.id);
                  void useStore.getState().sendKept(id);
                }}
                onEdit={bot?.closed ? undefined : () => editUnsent(item)}
                onDelete={() => removeUnsent(item.id)}
              />
            ))}
          </ScrollView>
        )}
      </KeyboardPage>

      <FindInConversation
        open={bot ? bot.finding : finding}
        conversation={conversation}
        onClose={() => (bot ? bot.onFound() : setFinding(false))}
        onPick={goTo}
      />
      <ConversationMenu
        conversation={conversation}
        step={step}
        onStep={setStep}
        onFind={() => setFinding(true)}
        onGone={navigation.goBack}
      />
      <DeviceSheet
        open={Boolean(reassigningMessage)}
        onClose={() => setReassigningMessage(null)}
        title="Choose another device"
        note="The message is taken back from its computer and sent again to the one you pick."
        selectedDeviceId={reassigningMessage?.computerId}
        onSelect={(deviceId) => {
          const target = reassigningMessage;
          if (!target) return;
          void attempt(() => moveWaitingToDevice(id, target.id, deviceId));
        }}
      />
      {!bot && !kept ? (
        <ForkConversationSheet
          open={Boolean(forkTurn)}
          conversation={conversation}
          atTurn={forkTurn}
          onClose={() => setForkTurn(null)}
          onForked={(forkedId) => navigation.navigate("Conversation", { id: forkedId })}
        />
      ) : null}
      {!bot && !kept ? (
        <BottomSheet
          open={Boolean(switchPrompt)}
          onClose={() => setSwitchPrompt(null)}
          title="Switch model"
        >
          <View className="pb-2">
            {agentSettings.model.list.map((item) => (
              <OptionRow
                key={item.id}
                label={item.label}
                line={item.detail ?? undefined}
                selected={item.id === agentSettings.model.value}
                onPress={() => {
                  const promptToRetry = switchPrompt;
                  setSwitchPrompt(null);
                  if (!promptToRetry) return;
                  agentSettings.pickModel(item.id);
                  void attempt(async () => {
                    await send(id, { text: expandPrompt(promptToRetry), model: item.id });
                    useAgents.getState().settle(id, id, { model: item.id });
                  });
                }}
              />
            ))}
          </View>
        </BottomSheet>
      ) : null}
    </>
  );
}
