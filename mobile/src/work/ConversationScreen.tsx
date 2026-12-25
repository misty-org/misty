import { parseBotWorkspaceId } from "@misty/work/bots/bot_identity";
import { providerProblem } from "@misty/work/bots/provider_status";
import { detectChatDeviceMarkers } from "@misty/work/conversation/device_markers";
import { withReplyQuote } from "@misty/work/conversation/reply_quote";
import type { DevicePickerRequirements } from "@misty/work/devices/device_picker";
import { engineName } from "@misty/work/engines/engine_names";
import type { PlanAnswer, RequestAnswer } from "@misty/work/host/host_types";
import type { QueuedMessage } from "@misty/work/host/queued_messages";
import { planTitle } from "@misty/work/plans/plan_review";
import { planWaiting, questionWaiting } from "@misty/work/turns/turn_view";
import {
  afterSheet,
  Button,
  ComposerContext,
  EmptyState,
  IconButton,
  KeyboardPage,
  Notice,
  PageHeader,
  PaneLoading,
  Text,
  keyboardDismissMode,
} from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Ellipsis, FileDiff, Info } from "lucide-react-native";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ScrollView, View, type ScrollViewInstance, type TextInputInstance } from "react-native";
import { AgentsInWorkspace } from "@/editor/documents";
import { BotApprovalBlock } from "@/bots/BotApprovalBlock";
import { BotFace, useBotState } from "@/bots/BotRow";
import { useAgents } from "@/model/agent_store";
import { useDoing } from "@/model/asked";
import { useBot, useBots, useBotSync } from "@/model/bot_store";
import { useDeviceTrust } from "@/model/device_trust_store";
import { fileOfSent, useDraftFiles } from "@/model/draft_files";
import { useOnScreen } from "@/model/on_screen";
import { usePlace, useStore, type Message } from "@/model/store";
import { readTurn } from "@/model/turn_reading";
import type { Conversation } from "@/model/types";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { ApprovalAsk, QuestionAsk } from "./Asks";
import { DeviceSheet } from "./composer/DeviceSheet";
import { WorkComposer } from "./composer/WorkComposer";
import { ConversationMenu, type ConversationStep } from "./ConversationMenu";
import { FindInConversation } from "./FindInConversation";
import { ForceStop } from "./ForceStop";
import { Turn } from "./Turn";
import { WaitingMessage } from "./WaitingMessage";

export function ConversationScreen({ route, navigation }: NativeStackScreenProps<Pages, "Conversation">) {
  const conversation = useStore((state) => state.conversations.find((item) => item.id === route.params.id));
  return (
    <View className="flex-1 bg-charcoal-bg">
      {conversation ? (
        parseBotWorkspaceId(conversation.workspace_id) ? (
          <BotThread
            key={conversation.id}
            id={parseBotWorkspaceId(conversation.workspace_id)!}
            conversation={conversation}
            navigation={navigation}
          />
        ) : (
          <>
            {conversation.workspace_id ? <AgentsInWorkspace id={conversation.workspace_id} /> : null}
            <Transcript key={conversation.id} conversation={conversation} navigation={navigation} />
          </>
        )
      ) : (
        <>
          <PageHeader title="Conversation" onBack={navigation.goBack} />
          <EmptyState title="This conversation was archived" />
        </>
      )}
    </View>
  );
}

/** A Bot's thread: inline reachable-only device picker, live approval questions, and honest Stop. */
function BotThread({
  id,
  conversation,
  navigation,
}: {
  id: string;
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  useBotSync(id);
  const { bot, questions, jobs, name } = useBot(id);
  const state = useBotState(bot);
  const [pickedDeviceId, setPickedDeviceId] = useState<string | null>(
    bot?.default_device_id ?? (conversation.device_id || null),
  );
  // What stops the Bot is asked of the computer it would run on next, which isn't always its usual one.
  const deviceId = pickedDeviceId ?? bot?.default_device_id ?? "";
  const computer = useStore((state) => state.computers.find((item) => item.id === deviceId));
  const agent = useBots((state) => state.providers[deviceId]?.find((item) => item.id === bot?.provider));
  const online = Boolean(computer?.online);
  useEffect(() => {
    if (online) void useBots.getState().probe(deviceId).catch(() => undefined);
  }, [deviceId, online]);
  const blocked = computer?.online && bot ? providerProblem(agent, bot.provider, computer.name) : null;
  const { problem, setProblem, doing, run } = useDoing();
  const [choosing, setChoosing] = useState(false);
  const again = () => void run("check", () => useBots.getState().probe(deviceId, true));
  const interrupted = jobs.find((item) => item.state === "interrupted");
  const nameOf = (device: string) => useDeviceTrust.getState().devices.find((item) => item.device_id === device)?.name || device;
  const activeJob = jobs.find((item) => item.state === "running" || item.state === "waiting");
  const pendingQuestion = questions[0];

  const deviceRequirements = useMemo<DevicePickerRequirements>(
    () => ({
      provider: bot?.provider,
      needsBrowser: Boolean(bot?.card?.open_web_enabled || (bot?.card?.sites?.length ?? 0) > 0),
      needsCommandLock: Boolean(bot?.card?.command_line_enabled),
    }),
    [bot?.card?.command_line_enabled, bot?.card?.open_web_enabled, bot?.card?.sites?.length, bot?.provider],
  );

  return (
    <>
      <Transcript
        conversation={conversation}
        navigation={navigation}
        bot={{
          name: bot?.name ?? conversation.title,
          header: (
            <PageHeader
              title={conversation.title}
              line={name}
              leading={bot && <BotFace bot={bot} state={state} />}
              onBack={navigation.goBack}
              onPress={() => navigation.navigate("Bot", { id })}
              actions={
                <IconButton label="About this Bot" icon={Info} onPress={() => navigation.navigate("Bot", { id })} />
              }
            />
          ),
          blocked: blocked ? (
            <View className="mx-3 gap-2.5 rounded-xl bg-danger-wash px-3.5 py-3">
              <Text size="meta" tone="danger">{problem ?? blocked}</Text>
              <View className="flex-row flex-wrap gap-2">
                <Button label="Check again" busy={doing === "check"} onPress={again} />
                <Button label="Choose another device" onPress={() => setChoosing(true)} />
              </View>
            </View>
          ) : undefined,
          interrupted: interrupted ? (
            <View className="mx-3 gap-2.5 rounded-xl bg-row-hover px-3.5 py-3">
              <Text size="meta" tone="waiting">{`Interrupted on ${nameOf(interrupted.device_id)}: ${interrupted.title}`}</Text>
              {problem && !blocked ? <Text size="meta" tone="danger">{problem}</Text> : null}
              <View className="flex-row flex-wrap gap-2">
                <Button
                  label={`Stop waiting for ${nameOf(interrupted.device_id)}`}
                  busy={doing === "stop waiting"}
                  onPress={() => void run("stop waiting", () => useBots.getState().stopWaiting(interrupted))}
                />
                <Button
                  variant="primary"
                  label={computer ? `Continue on ${computer.name}` : "Choose where to continue"}
                  busy={doing === "continue"}
                  onPress={() =>
                    bot && computer
                      ? void run("continue", () =>
                          useStore.getState().send(conversation.id, {
                            text: `Continue interrupted job: ${interrupted.title}`,
                            deviceId,
                            bot: { provider: bot.provider, instructions: bot.instructions },
                          }),
                        )
                      : setChoosing(true)
                  }
                />
              </View>
            </View>
          ) : undefined,
          approvalCard:
            pendingQuestion && bot ? (
              <View className="px-3">
                <BotApprovalBlock question={pendingQuestion} botName={bot.name} botSeed={bot.id} botVariant={bot.avatar || undefined} />
              </View>
            ) : undefined,
          selectedDeviceId: pickedDeviceId,
          onSelectDevice: setPickedDeviceId,
          deviceRequirements,
          botMeta: bot
            ? {
                provider: bot.provider,
                instructions: bot.instructions,
              }
            : undefined,
          onStopJob: activeJob ? () => useBots.getState().stopJob(activeJob) : undefined,
        }}
      />
      <DeviceSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        title="Choose another device"
        note="The next message runs there. Nothing that already waits is moved."
        selectedDeviceId={deviceId}
        requirements={deviceRequirements}
        onSelect={(picked) => {
          setProblem(undefined);
          setPickedDeviceId(picked);
        }}
      />
    </>
  );
}

const shownAtOnce = 20;
const nearEnd = 120;
const wordsOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function Transcript({
  conversation,
  navigation,
  header,
  bot,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
  /** In place of its own, such as in the Editor. */
  header?: ReactNode;
  bot?: {
    name: string;
    header: ReactNode;
    blocked?: ReactNode;
    /** A job that stopped halfway, over the message box. */
    interrupted?: ReactNode;
    approvalCard?: ReactNode;
    selectedDeviceId: string | null;
    onSelectDevice: (deviceId: string) => void;
    deviceRequirements?: DevicePickerRequirements;
    botMeta?: Message["bot"];
    onStopJob?: () => Promise<void>;
  };
}) {
  const { id, turns, queued } = conversation;
  const { workspace, computer } = usePlace(conversation);
  const { load, loadOlder, answer, send, unsend, moveWaitingToDevice, steerWaiting, reorder, stop } =
    useStore.getState();
  const trustedDevices = useDeviceTrust((state) => state.devices);
  /** The run that was asked to stop and hasn't yet, and whether its process is being ended. */
  const [stopping, setStopping] = useState<{ runId: string; forced?: boolean }>();

  const scroller = useRef<ScrollViewInstance>(null);
  const input = useRef<TextInputInstance>(null);
  const followed = useRef("");
  const atEnd = useRef(true);
  const [shown, setShown] = useState(shownAtOnce);
  const [adding, setAdding] = useState(false);
  const [older, setOlder] = useState(false);
  const [step, setStep] = useState<ConversationStep>();
  const [finding, setFinding] = useState(false);
  const places = useRef(new Map<string, number>());
  const [problem, setProblem] = useState<string>();
  const [deciding, setDeciding] = useState(false);
  const [changing, setChanging] = useState(false);
  const [reassigningMessage, setReassigningMessage] = useState<QueuedMessage | null>(null);

  useOnScreen("conversation", id);
  useEffect(() => void load(id), [id, load]);

  const last = turns.at(-1);
  const reading = last && readTurn(last);
  const live = Boolean(reading?.live);
  const name = computer?.name ?? "Its computer";
  const asleep = !computer?.online;
  const approval = live ? reading?.body.approvals[0] : undefined;
  const question = live ? reading?.view?.questions.find(questionWaiting) : undefined;
  const plan = live && planWaiting(reading?.view?.plan) ? reading?.view?.plan : undefined;
  const review = plan?.review.state === "waiting" ? plan.review.requestId : undefined;
  const unreachable = asleep ? `${name} is asleep or offline. You can answer when it’s back.` : undefined;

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

  const again = useCallback(
    (prompt: string) =>
      void attempt(() =>
        send(id, {
          text: prompt,
          ...(bot?.selectedDeviceId ? { deviceId: bot.selectedDeviceId } : {}),
          ...(bot?.botMeta ? { bot: bot.botMeta } : {}),
        }),
      ),
    [attempt, bot?.botMeta, bot?.selectedDeviceId, id, send],
  );

  const openFile = useCallback(
    (runId: string, path: string) => navigation.navigate("Diff", { conversationId: id, runId, path }),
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
    atEnd.current = true;
    if (!changing || !review) {
      const enriched: Message = {
        ...message,
        ...(bot?.selectedDeviceId ? { deviceId: bot.selectedDeviceId } : {}),
        ...(bot?.botMeta ? { bot: bot.botMeta } : {}),
      };
      return (await attempt(() => send(id, enriched))) ? id : undefined;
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

  const waiting = queued.filter((message) => message.state === "waiting").map((message) => message.id);
  const swap = (at: number, to: number) => {
    const other = waiting[to];
    const moved = waiting[at];
    if (at < 0 || !other || !moved) return undefined;
    return () => void attempt(() => reorder(id, waiting.with(at, other).with(to, moved)));
  };

  const toFront = (at: number) => {
    const moved = waiting[at];
    // For the second one, moving up is the same.
    return at > 1 && moved ? () => void attempt(() => reorder(id, [moved, ...waiting.filter((other) => other !== moved)])) : undefined;
  };

  const showEarlier = async () => {
    if (turns.length <= shown) {
      setOlder(true);
      const read = await attempt(() => loadOlder(id));
      setOlder(false);
      if (!read) return;
    }
    setAdding(true);
    setShown((now) => now + shownAtOnce);
  };
  const goTo = (runId: string) => {
    const at = turns.findIndex((turn) => turn.run.id === runId);
    if (at < 0) return;
    atEnd.current = false;
    setShown((now) => Math.max(now, turns.length - at));
    // Turns that weren't drawn yet are given a moment to find their place.
    setTimeout(() => scroller.current?.scrollTo({ y: Math.max(0, (places.current.get(runId) ?? 0) - 12), animated: true }), turns.length - at > shown ? 400 : 60);
  };

  const running = live ? last?.run.id : undefined;
  const asked = running && stopping?.runId === running ? stopping : undefined;
  const handleStop = () =>
    void attempt(async () => {
      if (bot?.onStopJob) {
        await bot.onStopJob();
      } else {
        await stop(id);
      }
      if (running) setStopping({ runId: running });
    });
  const force = async () => {
    await stop(id, true);
    if (running) setStopping({ runId: running, forced: true });
  };
  // Nothing says it stopped until its computer does.
  const stopNotice = reading?.view?.unresponsive && !asked?.forced ? (
    <ForceStop agent={bot?.name ?? engineName(conversation.engine_id)} onForce={force} />
  ) : asked ? (
    <Notice
      message={asleep ? `Stopping when ${name} answers` : asked.forced ? `Force stopping on ${name}` : "Stopping"}
      action={asleep || asked.forced ? undefined : { label: "Force stop", onPress: () => void attempt(force) }}
      className="mx-3"
    />
  ) : null;
  const markers = detectChatDeviceMarkers(turns, (device) => trustedDevices.find((item) => item.device_id === device)?.name || device);
  const moved = markers.markerText ?? (markers.offlineBranchDevice ? `Continued offline on ${markers.offlineBranchDevice}` : undefined);
  const quote = useCallback(
    (text: string) => {
      const { drafts, write } = useAgents.getState();
      write(id, withReplyQuote(text, drafts[id] ?? ""));
      afterSheet(() => input.current?.focus());
    },
    [id],
  );

  const mark = `${turns.length}:${last?.nextSeq ?? 0}:${queued.length}`;
  const ask =
    bot?.approvalCard ??
    (approval ? (
      <ApprovalAsk key={approval.requestId} item={approval} unreachable={unreachable} onAnswer={say(approval.requestId)} />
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
      {bot?.header ?? header ?? (
        <PageHeader
          title={conversation.title}
          line={[workspace?.name, conversation.branch, computer?.name].filter(Boolean).join(" · ")}
          onBack={navigation.goBack}
          onPress={() => navigation.navigate("Overview", { id })}
          actions={
            <>
              <IconButton
                label="Changes in the workspace"
                icon={FileDiff}
                onPress={() => navigation.navigate("Changes", { workspaceId: conversation.workspace_id })}
              />
              <IconButton label="Conversation actions" icon={Ellipsis} onPress={() => setStep("menu")} />
            </>
          }
        />
      )}
      <KeyboardPage
        reading
        foot={
          <View className="gap-2">
            {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
            {bot?.interrupted}
            {stopNotice}
            {ask ?? bot?.blocked ?? (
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
                  selectedDeviceId={bot?.selectedDeviceId}
                  onSelectDevice={bot?.onSelectDevice}
                  deviceRequirements={bot?.deviceRequirements}
                  plain={changing}
                  autoFocus={changing}
                  inputRef={input}
                  prompt={changing ? "What should change?" : turns.length ? "Reply" : "What should it do?"}
                  context={
                    changing && plan ? (
                      <ComposerContext
                        label="Changes to"
                        text={planTitle(plan.markdown)}
                        onCancel={() => setChanging(false)}
                      />
                    ) : undefined
                  }
                  onStop={(live && !asleep) || Boolean(bot?.onStopJob) ? handleStop : undefined}
                  onSend={submit}
                />
              </>
            )}
          </View>
        }
      >
        {!conversation.loaded && (conversation.problem || !turns.length) ? (
          <PaneLoading label="Loading the conversation" problem={conversation.problem} onRetry={() => void load(id)} />
        ) : !turns.length && !queued.length ? (
          <EmptyState title={bot ? `Ask ${conversation.title} something` : "Nothing here yet"} />
        ) : (
          <ScrollView
            ref={scroller}
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center gap-6 px-4 py-4"
            keyboardDismissMode={keyboardDismissMode}
            keyboardShouldPersistTaps="handled"
            maintainVisibleContentPosition={adding ? { minIndexForVisible: 1 } : undefined}
            scrollEventThrottle={64}
            onScroll={({ nativeEvent: { contentOffset, contentSize, layoutMeasurement } }) => {
              atEnd.current = contentSize.height - layoutMeasurement.height - contentOffset.y < nearEnd;
            }}
            onLayout={() => {
              if (atEnd.current && followed.current) scroller.current?.scrollToEnd({ animated: false });
            }}
            onContentSizeChange={() => {
              if (adding) setAdding(false);
              if (followed.current === mark) return;
              if (atEnd.current) scroller.current?.scrollToEnd({ animated: Boolean(followed.current) });
              followed.current = mark;
            }}
          >
            {turns.length > shown || conversation.earlier ? (
              <Button variant="quiet" label="Show earlier messages" className="self-center" busy={older} onPress={() => void showEarlier()} />
            ) : null}
            {turns.slice(-shown).map((turn) => {
              const newest = turn === last;
              return (
                <View key={turn.run.id} onLayout={({ nativeEvent }) => void places.current.set(turn.run.id, nativeEvent.layout.y)}>
                <Turn
                  turn={turn}
                  onFile={openFile}
                  paused={newest && asleep && live && !ask && !plan ? `Waiting for ${name} to come back` : undefined}
                  onRetry={newest && !live && !queued.length ? again : undefined}
                  onQuote={quote}
                  onReview={bot ? undefined : openChanges}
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
                </View>
              );
            })}
            {moved ? <Text size="meta" tone="muted" className="text-center">{moved}</Text> : null}
            {queued.map((message) => {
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
          </ScrollView>
        )}
      </KeyboardPage>

      <FindInConversation open={finding} conversation={conversation} onClose={() => setFinding(false)} onPick={goTo} />
      <ConversationMenu conversation={conversation} step={step} onStep={setStep} onFind={() => setFinding(true)} onGone={navigation.goBack} />
      <DeviceSheet
        open={Boolean(reassigningMessage)}
        onClose={() => setReassigningMessage(null)}
        title="Choose another device"
        note="The message is taken back from its computer and sent again to the one you pick."
        selectedDeviceId={reassigningMessage?.computerId}
        requirements={bot?.deviceRequirements}
        onSelect={(deviceId) => {
          const target = reassigningMessage;
          if (!target) return;
          void attempt(async () => {
            await moveWaitingToDevice(id, target.id, deviceId);
            bot?.onSelectDevice(deviceId);
          });
        }}
      />
    </>
  );
}
