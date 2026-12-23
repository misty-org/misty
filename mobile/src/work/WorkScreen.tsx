import {
  ActionSheet,
  EmptyState,
  Icon,
  IconButton,
  NavRow,
  Notice,
  PageTitle,
  SectionHeading,
  SwipeRow,
  Text,
  useTabBarRoom,
} from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Archive, Ellipsis, Folder, ListFilter, Plus, Square } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { FoldersGroup } from "@/places/FoldersGroup";
import type { PagesNavigation } from "@/shell/pages";
import { BotRow } from "@/bots/BotRow";
import { useBots } from "@/model/bot_store";
import { useWorkspaceList } from "@/model/workspace_store";
import { isBotThread, useStore } from "@/model/store";
import { stateOf } from "@/model/turn_reading";
import type { Conversation } from "@/model/types";
import { ConversationRow } from "./ConversationRow";

/** Work from every computer in one list, what needs the person first. */
export function WorkScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { conversations, computers, workspaces, archive, stop } = useStore();
  const { bots, loaded, problem: unread, load } = useBots();
  const { problem: unlisted, load: loadWorkspaces } = useWorkspaceList();
  const [computerId, setComputerId] = useState<string>();
  const [filtering, setFiltering] = useState(false);
  const [problem, setProblem] = useState<string>();
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();
  const open = (id: string) => navigation.navigate("Conversation", { id });

  useEffect(() => void load(), [load]);
  useEffect(() => void loadWorkspaces(), [loadWorkspaces]);
  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);

  const shown = conversations.filter((item) => !isBotThread(item) && (!computerId || item.device_id === computerId));
  const shownBots = bots.filter((item) => !computerId || item.deviceId === computerId);
  const shownWorkspaces = workspaces.filter((item) => !computerId || item.computerId === computerId);
  const now: [string, Conversation[]][] = [
    ["Needs you", shown.filter((item) => stateOf(item) === "waiting")],
    ["Working", shown.filter((item) => stateOf(item) === "working")],
  ];
  const before: typeof now = [
    ["Recent", shown.filter((item) => stateOf(item) !== "waiting" && stateOf(item) !== "working")],
  ];
  const list = (groups: typeof now) =>
    groups.map(([title, items]) =>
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
    );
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
        {list(now)}
        <View>
          <SectionHeading title="Bots" />
          {unread ? <Notice tone="error" message={unread} action={{ label: "Try again", onPress: () => void load() }} className="mx-4 my-2" /> : null}
          {shownBots.map((bot) => <BotRow key={bot.botId} bot={bot} onPress={() => open(bot.sessionId)} />)}
          {loaded ? <NavRow mark={<Icon icon={Plus} color="cream-muted" />} label="New Bot" onPress={() => navigation.navigate("BotEditor")} /> : null}
        </View>
        <View>
          <SectionHeading title="Workspaces" end={<IconButton label="Add a workspace" icon={Plus} onPress={() => navigation.navigate("AddWorkspace", { computerId })} />} />
          {unlisted ? <Notice tone="error" message={unlisted} action={{ label: "Try again", onPress: () => void loadWorkspaces() }} className="mx-4 my-2" /> : null}
          {shownWorkspaces.slice(0, 3).map((item) => (
            <NavRow
              key={item.id}
              mark={<Icon icon={Folder} color="cream-muted" />}
              label={item.name}
              end={<Text oneLine size="meta" tone="muted" className="max-w-2/5">{computers.find((each) => each.id === item.computerId)?.name}</Text>}
              onPress={() => navigation.navigate("Workspace", { id: item.id })}
            />
          ))}
          <NavRow mark={<Icon icon={Ellipsis} color="cream-muted" />} label="All workspaces" onPress={() => navigation.navigate("Workspaces")} />
        </View>
        {list(before)}
        {shown.length || bots.length || !loaded ? null : (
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
