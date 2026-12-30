import { botSummary } from "@misty/work/bots/bot_conversations";
import type { WaitingItem } from "@misty/work/bots/waiting";
import { ChatRow, EmptyState, IconButton, Notice, PageTitle, PaneLoading, SectionHeading, StateMark, SwipeRow, useTabBarRoom } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { SlidersHorizontal, Users } from "lucide-react-native";
import { useEffect, useRef } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { shortTime } from "@/chats/time";
import { useBots } from "@/model/bot_store";
import { AgentRulesButton } from "@/permissions/AgentRulesButton";
import { useOpened } from "@/shell/opened";
import type { PagesNavigation } from "@/shell/pages";
import { askedOf } from "./bot_news";
import { BotFace, BotRow } from "./BotRow";
import { useShallow } from "zustand/react/shallow";
import { useOpenQuestions } from "./open_questions";
import { QuestionBlock } from "./QuestionBlock";

/** The person's Bots as people to text, whichever Space is open: what waits for them on top, then each Bot with its last words. */
export function BotsScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const { bots, conversations, waiting, questions, loaded, problem, load, markSeen } = useBots(
    useShallow((state) => ({
      bots: state.bots,
      conversations: state.conversations,
      waiting: state.waiting,
      questions: state.questions,
      loaded: state.loaded,
      problem: state.problem,
      load: state.load,
      markSeen: state.markSeen,
    })),
  );
  const asked = useOpenQuestions(askedOf(waiting, questions));
  const ended = waiting.filter((item) => item.kind === "finished" || item.kind === "failed");
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();
  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);
  const open = (id: string) => navigation.navigate("Conversation", { id });
  // The one that was heard from last is on top, as in any list of chats.
  const rows = bots
    .map((bot) => ({ bot, at: botSummary(conversations, bot.id).chat?.last_at ?? "" }))
    .sort((a, b) => b.at.localeCompare(a.at));
  return (
    <ScrollView ref={scroller} contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }} className="flex-1">
      <PageTitle
        title="Bots"
        actions={
          <>
            <AgentRulesButton page="bots" />
            <IconButton label="Bot groups" icon={Users} onPress={() => navigation.navigate("BotGroups")} />
          </>
        }
      />
      {problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void load() }} className="mx-4 my-2" /> : null}
      {asked.length || ended.length ? (
        <View className="pb-2">
          <SectionHeading title="Waiting for you" count={asked.length + ended.length} />
          <View className="gap-2">
            {asked.map((question) => <QuestionBlock key={question.id} question={question} onOpen={question.session_id ? () => open(question.session_id) : undefined} />)}
          </View>
          {ended.map((item) => (
            <EndedRow
              key={item.id}
              item={item}
              onPress={() => {
                markSeen(item);
                open(item.conversation_id || item.session_id);
              }}
            />
          ))}
        </View>
      ) : null}
      {rows.length && (asked.length || ended.length) ? <SectionHeading title="Bots" /> : null}
      {rows.map(({ bot }) => (
        <SwipeRow
          key={bot.id}
          actions={[
            { label: "Settings", icon: SlidersHorizontal, onPress: () => navigation.navigate("Bot", { id: bot.id }) },
          ]}
        >
          {(rowActions) => (
            <View className="bg-charcoal-bg">
              <BotRow
                {...rowActions}
                bot={bot}
                active={opened.is("Conversation", { id: bot.thread_id })}
                onPress={() => open(bot.thread_id)}
                onLongPress={() => navigation.navigate("Bot", { id: bot.id })}
              />
            </View>
          )}
        </SwipeRow>
      ))}
      {bots.length || problem ? null : loaded ? (
        <EmptyState title="No Bots yet" line="A Bot is an agent with a job of its own that you talk to like a person." action={{ label: "New Bot", onPress: onNew }} />
      ) : (
        <PaneLoading label="Opening your Bots" />
      )}
    </ScrollView>
  );
}

/** Work that is done or stuck, until its chat was opened. */
function EndedRow({ item, onPress }: { item: WaitingItem; onPress: () => void }) {
  const bot = useBots((state) => state.bots.find(({ id }) => id === item.bot_id));
  const failed = item.kind === "failed";
  const said = failed ? "Is stuck" : "Is done";
  return (
    <ChatRow
      face={<BotFace bot={bot ?? { id: item.run_id, avatar: "" }} size={36} />}
      name={bot?.name ?? "Your agent"}
      line={item.title || item.detail || said}
      when={shortTime(Date.parse(item.created_at))}
      hint={said}
      end={<StateMark state={failed ? "failed" : "done"} />}
      onPress={onPress}
    />
  );
}
