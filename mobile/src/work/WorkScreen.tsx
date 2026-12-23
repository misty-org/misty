import {
  ActionSheet,
  BotIcon,
  EmptyState,
  IconButton,
  Notice,
  PageTitle,
  SectionHeading,
  StateMark,
  SwipeRow,
  Text,
  useTabBarRoom,
} from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Archive, ListFilter, Square } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { FoldersGroup } from "@/places/FoldersGroup";
import type { PagesNavigation } from "@/shell/pages";
import { useStore } from "@/model/store";
import { stateOf } from "@/model/turn_reading";
import type { Bot, Conversation } from "@/model/types";
import { ConversationRow } from "./ConversationRow";

/** Work from every computer in one list, what needs the person first. */
export function WorkScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { conversations, computers, bots, archive, stop } = useStore();
  const [computerId, setComputerId] = useState<string>();
  const [filtering, setFiltering] = useState(false);
  const [problem, setProblem] = useState<string>();
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();
  const open = (id: string) => navigation.navigate("Conversation", { id });

  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);

  const shown = conversations.filter((item) => !computerId || item.device_id === computerId);
  const shownBots = bots.filter((item) => !computerId || item.computerId === computerId);
  const groups: [string, Conversation[]][] = [
    ["Needs you", shown.filter((item) => stateOf(item) === "waiting")],
    ["Working", shown.filter((item) => stateOf(item) === "working")],
    ["Recent", shown.filter((item) => stateOf(item) !== "waiting" && stateOf(item) !== "working")],
  ];
  return (
    <>
      <ScrollView ref={scroller} contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }} className="flex-1">
        <PageTitle
          title="Work"
          actions={
            <IconButton label="Filter by computer" icon={ListFilter} active={Boolean(computerId)} onPress={() => setFiltering(true)} />
          }
        />
        {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-4 my-2" /> : null}
        {groups.map(([title, items]) =>
          items.length ? (
            <View key={title}>
              <SectionHeading title={title} />
              {items.map((item) => (
                <SwipeRow
                  key={item.id}
                  actions={[
                    ...(stateOf(item) === "working" ? [{ label: "Stop", icon: Square, danger: true, onPress: () => void stop(item.id).catch((reason: Error) => setProblem(reason.message)) }] : []),
                    { label: "Archive", icon: Archive, onPress: () => archive(item.id) },
                  ]}
                >
                  {(rowActions) => <ConversationRow {...rowActions} conversation={item} onPress={() => open(item.id)} />}
                </SwipeRow>
              ))}
            </View>
          ) : null,
        )}
        {shownBots.length ? (
          <View>
            <SectionHeading title="Bots" />
            {shownBots.map((bot) => <BotRow key={bot.id} bot={bot} />)}
          </View>
        ) : null}
        {shown.length || shownBots.length ? null : (
          <EmptyState title="No work here yet" action={{ label: "New conversation", onPress: onNew }} />
        )}
        <FoldersGroup computerId={computerId} />
      </ScrollView>
      <ActionSheet
        open={filtering}
        onClose={() => setFiltering(false)}
        label="Filter by computer"
        rows={[
          { label: "All computers", selected: !computerId, onPress: () => setComputerId(undefined) },
          ...computers.map((item) => ({
            label: item.name,
            detail: item.online ? undefined : "Offline",
            selected: item.id === computerId,
            onPress: () => setComputerId(item.id),
          })),
        ]}
      />
    </>
  );
}

function BotRow({ bot }: { bot: Bot }) {
  return (
    <View accessible className="flex-row items-center gap-3 px-4 py-2">
      <BotIcon seed={bot.id} size={27} state={bot.state === "working" ? "working" : bot.state === "waiting" ? "needs_you" : "idle"} />
      <View className="min-w-0 flex-1">
        <Text oneLine tone="bright" weight="medium">{bot.name}</Text>
        <Text oneLine size="meta" tone="muted">{bot.detail}</Text>
      </View>
      {bot.state === "idle" ? null : <StateMark state={bot.state} />}
    </View>
  );
}
