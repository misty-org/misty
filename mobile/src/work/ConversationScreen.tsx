import { parseBotWorkspaceId } from "@misty/work/bots/bot_identity";
import { providerProblem } from "@misty/work/bots/provider_status";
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
import { FileDiff, Info } from "lucide-react-native";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ScrollView, View, type ScrollViewInstance, type TextInputInstance } from "react-native";
import { BotFace, useBotState } from "@/bots/BotRow";
import { useAgents } from "@/model/agent_store";
import { useBot, useBots, useBotSync } from "@/model/bot_store";
import { fileOfSent, useDraftFiles } from "@/model/draft_files";
import { useDoing } from "@/model/asked";
import { usePlace, useStore, type Message } from "@/model/store";
import { readTurn } from "@/model/turn_reading";
import type { Conversation } from "@/model/types";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { ApprovalAsk, QuestionAsk } from "./Asks";
import { WorkComposer } from "./composer/WorkComposer";
import { Turn } from "./Turn";
import { WaitingMessage } from "./WaitingMessage";

export function ConversationScreen({ route, navigation }: NativeStackScreenProps<Pages, "Conversation">) {
  const conversation = useStore((state) => state.conversations.find((item) => item.id === route.params.id));
  return (
    <View className="flex-1 bg-charcoal-bg">
      {conversation ? (
        parseBotWorkspaceId(conversation.workspace_id) ? (
          <BotThread key={conversation.id} id={parseBotWorkspaceId(conversation.workspace_id)!} conversation={conversation} navigation={navigation} />
        ) : (
          <Transcript key={conversation.id} conversation={conversation} navigation={navigation} />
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

/** A Bot's one thread. It has no workspace, so it opens the Bot itself instead of changes and an overview. */
function BotThread({ id, conversation, navigation }: { id: string; conversation: Conversation; navigation: PagesNavigation }) {
  useBotSync(id);
  const { bot, computer, agent, name } = useBot(id);
  const state = useBotState(bot);
  const blocked = computer?.online && bot ? providerProblem(agent, bot.provider, name) : null;
  const { problem, doing, run } = useDoing();
  const again = () => void run("check", () => useBots.getState().probe(bot?.deviceId ?? "", true));
  return (
    <Transcript
      conversation={conversation}
      navigation={navigation}
      bot={{
        header: (
          <PageHeader
            title={conversation.title}
            line={name}
            leading={bot && <BotFace bot={bot} state={state} />}
            onBack={navigation.goBack}
            onPress={() => navigation.navigate("Bot", { id })}
            actions={<IconButton label="About this Bot" icon={Info} onPress={() => navigation.navigate("Bot", { id })} />}
          />
        ),
        blocked: blocked ? <Notice tone="error" message={problem ?? blocked} action={{ label: doing ? "Checking…" : "Check again", onPress: again }} className="mx-3" /> : undefined,
      }}
    />
  );
}

/** How many turns are drawn at first, and how many more each time earlier ones are asked for. */
const shownAtOnce = 20;
/** How near the end the page has to be to follow what the agent writes. */
const nearEnd = 120;

const wordsOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

function Transcript({ conversation, navigation, bot }: { conversation: Conversation; navigation: PagesNavigation; /** Given for a Bot's thread: its own header, and why its agent can't start. */ bot?: { header: ReactNode; blocked?: ReactNode } }) {
  const { id, turns, queued } = conversation;
  const { workspace, computer } = usePlace(conversation);
  const { load, answer, send, unsend, steerWaiting, reorder, stop } = useStore.getState();
  const scroller = useRef<ScrollViewInstance>(null);
  const input = useRef<TextInputInstance>(null);
  // What the page last followed. Opening a fold makes it taller too, and that must not move what the
  // person is reading.
  const followed = useRef("");
  const atEnd = useRef(true);
  const [shown, setShown] = useState(shownAtOnce);
  const [adding, setAdding] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [deciding, setDeciding] = useState(false);
  /** The person is writing what a plan should change. */
  const [changing, setChanging] = useState(false);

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
  const again = useCallback((prompt: string) => void attempt(() => send(id, { text: prompt })), [attempt, id, send]);
  const openFile = useCallback((runId: string, path: string) => navigation.navigate("Diff", { conversationId: id, runId, path }), [id, navigation]);
  const say = (requestId: string) => (said: RequestAnswer) => answer(id, last?.run.id ?? "", requestId, said);
  const decide = async (requestId: string, answer: PlanAnswer) => {
    setDeciding(true);
    const sent = await attempt(() => say(requestId)({ kind: "plan", answer }));
    setDeciding(false);
    return sent;
  };
  const submit = async (message: Message) => {
    atEnd.current = true;
    if (!changing || !review) return (await attempt(() => send(id, message))) ? id : undefined;
    const sent = await decide(review, { plan: "keep_planning", note: message.text });
    if (sent) setChanging(false);
    return sent ? id : undefined;
  };
  /** Takes a waiting message back into the box, in front of what is already there. */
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

  const mark = `${turns.length}:${last?.nextSeq ?? 0}:${queued.length}`;
  const ask = approval ? (
    <ApprovalAsk key={approval.requestId} item={approval} unreachable={unreachable} onAnswer={say(approval.requestId)} />
  ) : question ? (
    <QuestionAsk key={question.requestId} item={question} engine={conversation.engine_id} unreachable={unreachable} onAnswer={say(question.requestId)} />
  ) : null;
  return (
    <>
      {bot?.header ?? <PageHeader
        title={conversation.title}
        line={[workspace?.name, conversation.branch, computer?.name].filter(Boolean).join(" · ")}
        onBack={navigation.goBack}
        onPress={() => navigation.navigate("Overview", { id })}
        actions={<IconButton label="Changes in the workspace" icon={FileDiff} onPress={() => navigation.navigate("Changes", { workspaceId: conversation.workspace_id })} />}
      />}
      <KeyboardPage
        foot={
          <View className="gap-2">
            {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
            {ask ?? bot?.blocked ?? (
              <>
                {asleep ? (
                  <Text size="meta" tone="muted" className="px-5">
                    {`${name} is asleep or offline. What you send waits for it.`}
                  </Text>
                ) : null}
                <WorkComposer
                  // What a plan should change is another box than the next message.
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
                  prompt={changing ? "What should change?" : turns.length ? "Reply" : "What should it do?"}
                  context={
                    changing && plan ? <ComposerContext label="Changes to" text={planTitle(plan.markdown)} onCancel={() => setChanging(false)} /> : undefined
                  }
                  onStop={live && !asleep ? () => void attempt(() => stop(id)) : undefined}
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
            contentContainerClassName="gap-6 px-4 py-4"
            keyboardDismissMode={keyboardDismissMode}
            keyboardShouldPersistTaps="handled"
            // Only while earlier turns go in above: otherwise opening a fold would move the line that was pressed.
            maintainVisibleContentPosition={adding ? { minIndexForVisible: 1 } : undefined}
            scrollEventThrottle={64}
            onScroll={({ nativeEvent: { contentOffset, contentSize, layoutMeasurement } }) => {
              atEnd.current = contentSize.height - layoutMeasurement.height - contentOffset.y < nearEnd;
            }}
            // A taller message box or the keyboard leaves less room.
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
            {turns.length > shown ? (
              <Button variant="quiet" label="Show earlier messages" className="self-center" onPress={() => {
                setAdding(true);
                setShown(shown + shownAtOnce);
              }} />
            ) : null}
            {turns.slice(-shown).map((turn) => {
              const newest = turn === last;
              return (
                <Turn
                  key={turn.run.id}
                  turn={turn}
                  onFile={openFile}
                  paused={newest && asleep && live && !ask && !plan ? `Waiting for ${name} to come back` : undefined}
                  onRetry={newest && !live && !queued.length ? again : undefined}
                  plan={
                    newest && review && !asleep
                      ? {
                          busy: deciding,
                          onApprove: () => void decide(review, { plan: "approve" }),
                          onChange: () => setChanging(true),
                        }
                      : undefined
                  }
                />
              );
            })}
            {queued.map((message) => {
              const at = waiting.indexOf(message.id);
              return (
                <WaitingMessage
                  key={message.id}
                  message={message}
                  computer={name}
                  working={live && !asleep}
                  // A running agent can only be told words.
                  onSendNow={live && !asleep && !message.attachments.length ? () => void attempt(() => steerWaiting(id, message.id)) : undefined}
                  onMove={{ up: swap(at, at - 1), down: swap(at, at + 1) }}
                  onEdit={() => edit(message)}
                  onCancel={() => void attempt(() => unsend(id, message.id))}
                />
              );
            })}
          </ScrollView>
        )}
      </KeyboardPage>
    </>
  );
}
