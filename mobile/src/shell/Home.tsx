import { EmptyState, IconButton, MistyMark, Press, TabBar, TopBar, type TabItem } from "@misty/ui-native";
import { useIsFocused, useNavigation } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Brain,
  Calendar,
  Library,
  List,
  MessagesSquare,
  PanelsTopLeft,
  Plus,
  Search,
} from "lucide-react-native";
import { memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { View } from "react-native";
import { CalendarScreen } from "@/calendar/CalendarScreen";
import { ChatsScreen } from "@/chats/ChatsScreen";
import { PersonAvatar } from "@/chats/PersonAvatar";
import { NewMessageSheet } from "@/chats/NewMessageSheet";
import { LibraryScreen } from "@/library/LibraryScreen";
import { NewFileSheet } from "@/library/NewFileSheet";
import { useMe } from "@/model/account_store";
import { useBots } from "@/model/bot_store";
import { unreadIn, useChats } from "@/model/chat_store";
import { useNotices } from "@/model/notice_store";
import { useStore } from "@/model/store";
import { stateOf } from "@/model/turn_reading";
import { SearchSheet } from "@/search/SearchSheet";
import { useBack } from "@/shell/back";
import { openTab, useHomeTab, type Tab } from "@/shell/home_tab";
import { useBeside, useOpened } from "@/shell/opened";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { NewTaskSheet } from "@/tasks/NewTaskSheet";
import { TasksScreen } from "@/tasks/TasksScreen";
import { NewConversationSheet } from "@/work/NewConversationSheet";
import { WorkScreen } from "@/work/WorkScreen";

// Home draws again on every change of tab, and as a page opens over it or closes. Its pages don't.
const Work = memo(WorkScreen);
const Chats = memo(ChatsScreen);
const Tasks = memo(TasksScreen);
const Files = memo(LibraryScreen);
const Plan = memo(CalendarScreen);

/** What the button beside the tabs makes in each. */
const news: Record<Tab, string> = {
  work: "New conversation",
  calendar: "Add to calendar",
  chats: "New message",
  tasks: "New task",
  library: "Add to the library",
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
export function Home({ route }: NativeStackScreenProps<Pages, "Home">) {
  return useBeside() ? <NothingOpen /> : <HomeLists params={route.params} />;
}

/** The app's tabs under the one top bar they share. */
export function HomeLists({ params }: { /** What Home was last opened with. */ params: Pages["Home"] }) {
  const tab = useHomeTab((state) => state.tab);
  const opened = useOpened();
  const asked = useRef(params);
  useEffect(() => {
    if (asked.current === params) return;
    asked.current = params;
    if (params?.tab) openTab(params.tab);
  }, [params]);
  const [sheet, setSheet] = useState<"search" | "new">();
  const [returns, setReturns] = useState(0);
  const [calendarNewTrigger, setCalendarNewTrigger] = useState(0);
  const focused = useIsFocused();
  const navigation = useNavigation<PagesNavigation>();
  const account = useMe();
  const bots = useBots((state) => state.bots);
  const threads = useStore((state) => state.conversations.filter((item) => stateOf(item) === "waiting").length);
  const asking = useBots((state) => state.questions.filter((q) => q.state === "pending").length);
  const mutedSpaces = useNotices((state) => state.mutedSpaces);
  const unread = useChats((state) => unreadIn(state.chats, mutedSpaces));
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
    { value: "work", label: "Work", icon: PanelsTopLeft, count: threads + asking },
    { value: "calendar", label: "Calendar", icon: Calendar },
    { value: "chats", label: "Chats", icon: MessagesSquare, count: unread },
    { value: "tasks", label: "Tasks", icon: List },
    { value: "library", label: "Library", icon: Library },
  ];
  const close = () => setSheet(undefined);
  const make = useCallback(() => setSheet("new"), []);
  // Beside an open page, Back is that page's.
  useBack(tab !== "work" && !opened.any, () => openTab("work"));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <TopBar
        walkers={walkers}
        paused={!focused || Boolean(sheet)}
        leading={
          <Press
            accessibilityLabel="Account and settings"
            hitSlop={12}
            wash="rounded-full bg-control-active"
            className="ml-2"
            onPress={() => navigation.navigate("Settings")}
          >
            <PersonAvatar id={account.id} name={account.username} picture={account.picture} outline={account.outline} size="xs" />
          </Press>
        }
        trailing={
          <View className="flex-row items-center gap-1">
            <IconButton label="Memory" icon={Brain} onPress={() => navigation.navigate("Memory")} />
            <IconButton label="Search" icon={Search} onPress={() => setSheet("search")} />
          </View>
        }
      />
      <View className="flex-1">
        <Pane shown={tab === "work"}><Work returns={returns} onNew={make} /></Pane>
        <Pane shown={tab === "calendar"}><Plan newTrigger={calendarNewTrigger} /></Pane>
        <Pane shown={tab === "chats"}><Chats returns={returns} onNew={make} /></Pane>
        <Pane shown={tab === "tasks"}><Tasks shown={tab === "tasks"} returns={returns} onNew={make} /></Pane>
        <Pane shown={tab === "library"}><Files returns={returns} onNew={make} /></Pane>
      </View>
      <TabBar
        items={tabs}
        value={tab}
        onChange={openTab}
        onReselect={() => setReturns((count) => count + 1)}
        action={{
          label: news[tab],
          icon: Plus,
          onPress: () => {
            if (tab === "calendar") {
              setCalendarNewTrigger((n) => n + 1);
            } else {
              setSheet("new");
            }
          },
        }}
      />
      <SearchSheet open={sheet === "search"} onClose={close} />
      <NewConversationSheet
        open={sheet === "new" && tab === "work"}
        onClose={close}
        onStarted={(id) => navigation.navigate("Conversation", { id })}
      />
      <NewMessageSheet
        open={sheet === "new" && tab === "chats"}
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
