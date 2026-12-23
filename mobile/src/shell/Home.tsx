import { Avatar, IconButton, Press, TabBar, TopBar, type TabItem } from "@misty/ui-native";
import { useIsFocused, useNavigation } from "@react-navigation/native";
import { Library, List, MessagesSquare, PanelsTopLeft, Plus, Search } from "lucide-react-native";
import { useMemo, useState, type ReactNode } from "react";
import { View } from "react-native";
import { ChatsScreen } from "@/chats/ChatsScreen";
import { NewMessageSheet } from "@/chats/NewMessageSheet";
import { LibraryScreen } from "@/library/LibraryScreen";
import { NewFileSheet } from "@/library/NewFileSheet";
import { unreadIn, useChats } from "@/model/chat_store";
import { useNotices } from "@/model/notice_store";
import { useBots } from "@/model/bot_store";
import { useMe } from "@/model/account_store";
import { useStore } from "@/model/store";
import { stateOf } from "@/model/turn_reading";
import { useBack } from "@/shell/back";
import type { PagesNavigation } from "@/shell/pages";
import { SearchSheet } from "@/search/SearchSheet";
import { NewTaskSheet } from "@/tasks/NewTaskSheet";
import { TasksScreen } from "@/tasks/TasksScreen";
import { NewConversationSheet } from "@/work/NewConversationSheet";
import { WorkScreen } from "@/work/WorkScreen";

type Tab = "work" | "chats" | "tasks" | "library";

/** What the button beside the tabs makes in each. */
const news: Record<Tab, string> = { work: "New conversation", chats: "New message", tasks: "New task", library: "Add to the library" };

/** The app's tabs under the one top bar they share. */
export function Home() {
  const [tab, setTab] = useState<Tab>("work");
  const [sheet, setSheet] = useState<"search" | "new">();
  const [returns, setReturns] = useState(0);
  const focused = useIsFocused();
  const navigation = useNavigation<PagesNavigation>();
  const account = useMe();
  const bots = useBots((state) => state.bots);
  const threads = useStore((state) => state.conversations.filter((item) => stateOf(item) === "waiting").length);
  const asking = useBots((state) => state.bots.filter((bot) => Object.values(state.deviceWork).some((item) => item.botId === bot.botId && item.status === "needs_input")).length);
  const mutedSpaces = useNotices((state) => state.mutedSpaces);
  const unread = useChats((state) => unreadIn(state.chats, mutedSpaces));
  const walkers = useMemo(
    () => ["engine:claude", "engine:codex", "engine:gemini", ...bots.map((bot) => `bot:${bot.botId}:${bot.avatar ?? ""}`)],
    [bots],
  );
  const tabs: TabItem<Tab>[] = [
    { value: "work", label: "Work", icon: PanelsTopLeft, count: threads + asking },
    { value: "chats", label: "Chats", icon: MessagesSquare, count: unread },
    { value: "tasks", label: "Tasks", icon: List },
    { value: "library", label: "Library", icon: Library },
  ];
  const close = () => setSheet(undefined);
  useBack(tab !== "work", () => setTab("work"));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <TopBar
        walkers={walkers}
        paused={!focused || Boolean(sheet)}
        leading={
          <Press accessibilityLabel="Account and settings" hitSlop={12} wash="rounded-full bg-control-active" className="ml-2" onPress={() => navigation.navigate("Settings")}>
            <Avatar id={account.id} name={account.username} picture={account.picture} size="xs" />
          </Press>
        }
        trailing={<IconButton label="Search" icon={Search} onPress={() => setSheet("search")} />}
      />
      <View className="flex-1">
        <Pane shown={tab === "work"}><WorkScreen returns={returns} onNew={() => setSheet("new")} /></Pane>
        <Pane shown={tab === "chats"}><ChatsScreen returns={returns} onNew={() => setSheet("new")} /></Pane>
        <Pane shown={tab === "tasks"}><TasksScreen returns={returns} onNew={() => setSheet("new")} /></Pane>
        <Pane shown={tab === "library"}><LibraryScreen returns={returns} onNew={() => setSheet("new")} /></Pane>
      </View>
      <TabBar
        items={tabs}
        value={tab}
        onChange={setTab}
        onReselect={() => setReturns((count) => count + 1)}
        action={{ label: news[tab], icon: Plus, onPress: () => setSheet("new") }}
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
      <NewFileSheet open={sheet === "new" && tab === "library"} onClose={close} onAdded={(id) => navigation.navigate("File", { id })} />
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
