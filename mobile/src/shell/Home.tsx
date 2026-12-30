import { EmptyState, IconButton, MistyMark, Press, SpaceButton, TabBar, TopBar, type TabItem } from "@misty/ui-native";
import { useIsFocused, useNavigation } from "@react-navigation/native";
import { Bot, Library, ListTodo, MessagesSquare, PanelsTopLeft, Plus, Search } from "lucide-react-native";
import { memo, useCallback, useMemo, useState, type ReactNode } from "react";
import { View } from "react-native";
import { botNews } from "@/bots/bot_news";
import { BotsScreen } from "@/bots/BotsScreen";
import { ChatsScreen } from "@/chats/ChatsScreen";
import { PersonAvatar } from "@/chats/PersonAvatar";
import { NewMessageSheet } from "@/chats/NewMessageSheet";
import { LibraryScreen } from "@/library/LibraryScreen";
import { NewFileSheet } from "@/library/NewFileSheet";
import { useMe } from "@/model/account_store";
import { useBots } from "@/model/bot_store";
import { unreadIn, useChats, useCurrentSpace } from "@/model/chat_store";
import { useNotices } from "@/model/notice_store";
import { useSpace, useSpaces } from "@/model/space_store";
import { isBotThread, useStore } from "@/model/store";
import { stateOf } from "@/model/turn_reading";
import { useIsHere } from "@/model/workspace_store";
import { SearchSheet } from "@/search/SearchSheet";
import { useBack } from "@/shell/back";
import { openStart, openTab, useHomeTab, type Tab } from "@/shell/home_tab";
import { useBeside, useOpened } from "@/shell/opened";
import type { PagesNavigation } from "@/shell/pages";
import { YoursSheet } from "@/shell/YoursSheet";
import { SpaceFace } from "@/spaces/SpaceFace";
import { SpaceSwitcher } from "@/spaces/SpaceSwitcher";
import { NewTaskSheet } from "@/tasks/NewTaskSheet";
import { TasksScreen } from "@/tasks/TasksScreen";
import { NewConversationSheet } from "@/work/NewConversationSheet";
import { WorkScreen } from "@/work/WorkScreen";

// Home draws again on every change of tab, and as a page opens over it or closes. Its pages don't.
const Work = memo(WorkScreen);
const Tasks = memo(TasksScreen);
const Social = memo(ChatsScreen);
const Files = memo(LibraryScreen);
const Bots = memo(BotsScreen);

/** What the button beside the tabs makes in each. */
const makes: Record<Tab, string> = {
  work: "New conversation",
  tasks: "New task",
  social: "New message",
  library: "Add to the library",
  bots: "New Bot",
};

/** Beside the list, until something in it is opened. */
function NothingOpen() {
  const { covered } = useOpened();
  return (
    <View className="flex-1 bg-charcoal-bg">
      {covered ? null : <EmptyState mark={<MistyMark size={36} color="cream-muted" />} title="Nothing open" line="Choose something in the list to see it here." />}
    </View>
  );
}

/** The first page. With room for a page beside them, the tabs are in a column of their own and this is what is under every page there. */
export function Home() {
  return useBeside() ? <NothingOpen /> : <HomeLists />;
}

/** The open Space's pages and the person's Bots under the one top bar they share: the Space at its start, the person at its end. */
export function HomeLists() {
  const { tab, start } = useHomeTab();
  const opened = useOpened();
  const [sheet, setSheet] = useState<"spaces" | "yours" | "search" | "new">();
  const [returns, setReturns] = useState(0);
  const focused = useIsFocused();
  const navigation = useNavigation<PagesNavigation>();
  const account = useMe();
  const bots = useBots((state) => state.bots);
  const space = useCurrentSpace();
  const spaceId = space?.id ?? "";
  const shown = useSpace(spaceId)?.space ?? space;
  const isHere = useIsHere();
  const threads = useStore((state) => state.conversations.filter((item) => !isBotThread(item) && stateOf(item) === "waiting" && isHere(item)).length);
  const news = useBots((state) => botNews(state.conversations, state.waiting, state.questions));
  const mutedSpaces = useNotices((state) => state.mutedSpaces);
  const unread = useChats((state) => unreadIn(state.chats.filter((chat) => chat.spaceId === spaceId), mutedSpaces));
  const elsewhere = useChats((state) => unreadIn(state.chats.filter((chat) => chat.spaceId !== spaceId), mutedSpaces));
  const invited = useSpaces((state) => state.invitations.length);
  const walkers = useMemo(
    () => [
      "engine:claude",
      "engine:codex",
      "engine:gemini",
      ...bots.map((bot) => `bot:${bot.id}:${bot.avatar ?? ""}`),
    ],
    [bots],
  );
  const tabs: TabItem<Tab>[] = [
    { value: "work", label: "Work", icon: PanelsTopLeft, count: threads },
    { value: "tasks", label: "Tasks", icon: ListTodo },
    { value: "social", label: "Social", icon: MessagesSquare, count: unread },
    { value: "library", label: "Library", icon: Library },
    { value: "bots", label: "Bots", icon: Bot, count: news, apart: true },
  ];
  const close = () => setSheet(undefined);
  const make = useCallback(() => setSheet("new"), []);
  const newBot = useCallback(() => navigation.navigate("NewBot"), [navigation]);
  // Beside an open page, Back is that page's.
  useBack(tab !== start && !opened.any, openStart);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <TopBar
        walkers={walkers}
        paused={!focused || Boolean(sheet)}
        leading={
          shown ? (
            <SpaceButton face={<SpaceFace space={shown} />} name={shown.name} waiting={elsewhere + invited} onPress={() => setSheet("spaces")} />
          ) : null
        }
        trailing={
          <View className="flex-row items-center gap-2">
            <IconButton label="Search" icon={Search} onPress={() => setSheet("search")} />
            <Press
              accessibilityLabel="Your pages and settings"
              hitSlop={9}
              wash="rounded-full bg-control-active"
              className="mr-1"
              onPress={() => setSheet("yours")}
            >
              <PersonAvatar id={account.id} name={account.username} picture={account.picture} outline={account.outline} size="xs" />
            </Press>
          </View>
        }
      />
      <View className="flex-1">
        {/* With a key, what is typed, picked or scrolled to in one Space stays out of the next. */}
        <Pane shown={tab === "work"}><Work key={spaceId} returns={returns} onNew={make} /></Pane>
        <Pane shown={tab === "tasks"}><Tasks key={spaceId} shown={tab === "tasks"} returns={returns} onNew={make} /></Pane>
        <Pane shown={tab === "social"}><Social returns={returns} onNew={make} /></Pane>
        <Pane shown={tab === "library"}><Files key={spaceId} returns={returns} onNew={make} /></Pane>
        <Pane shown={tab === "bots"}><Bots returns={returns} onNew={newBot} /></Pane>
      </View>
      <TabBar
        items={tabs}
        value={tab}
        onChange={openTab}
        onReselect={() => setReturns((count) => count + 1)}
        action={{
          label: makes[tab],
          icon: Plus,
          onPress: tab === "bots" ? newBot : make,
        }}
      />
      <SpaceSwitcher open={sheet === "spaces"} onClose={close} />
      <YoursSheet open={sheet === "yours"} onClose={close} />
      <SearchSheet open={sheet === "search"} onClose={close} />
      <NewConversationSheet
        open={sheet === "new" && tab === "work"}
        onClose={close}
        onStarted={(id) => navigation.navigate("Conversation", { id })}
      />
      <NewMessageSheet
        open={sheet === "new" && tab === "social"}
        onClose={close}
        onOpen={(id) => navigation.navigate("Chat", { id })}
      />
      <NewTaskSheet open={sheet === "new" && tab === "tasks"} onClose={close} />
      <NewFileSheet
        open={sheet === "new" && tab === "library"}
        onClose={close}
        onAdded={(id) => navigation.navigate("File", { id })}
      />
    </View>
  );
}

/** A tab's page. It stays mounted while another is open, so it keeps its place. */
function Pane({ shown, children }: { shown: boolean; children: ReactNode }) {
  return (
    <View style={{ display: shown ? "flex" : "none" }} className="absolute inset-0">
      {children}
    </View>
  );
}
