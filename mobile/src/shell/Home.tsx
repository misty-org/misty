import { Avatar, EmptyState, IconButton, Press, TabBar, TopBar, type TabItem } from "@misty/ui-native";
import { useIsFocused, useNavigation } from "@react-navigation/native";
import { List, MessagesSquare, PanelsTopLeft, Plus, Search } from "lucide-react-native";
import { useMemo, useState, type ReactNode } from "react";
import { View } from "react-native";
import { useStore } from "@/model/store";
import type { PagesNavigation } from "@/shell/pages";
import { SearchSheet } from "@/shell/SearchSheet";
import { NewConversationSheet } from "@/work/NewConversationSheet";
import { WorkScreen } from "@/work/WorkScreen";

type Tab = "work" | "chats" | "tasks";

/** What the button beside the tabs makes in each. */
const news: Record<Tab, string> = { work: "New conversation", chats: "New message", tasks: "New task" };

/** The app's tabs under the one top bar they share. */
export function Home() {
  const [tab, setTab] = useState<Tab>("work");
  const [sheet, setSheet] = useState<"search" | "new">();
  const [returns, setReturns] = useState(0);
  const focused = useIsFocused();
  const navigation = useNavigation<PagesNavigation>();
  const bots = useStore((state) => state.bots);
  const waiting = useStore((state) => state.conversations.filter((item) => item.state === "waiting").length);
  const walkers = useMemo(
    () => ["engine:claude", "engine:codex", "engine:gemini", ...bots.map((bot) => `bot:${bot.id}`)],
    [bots],
  );
  const tabs: TabItem<Tab>[] = [
    { value: "work", label: "Work", icon: PanelsTopLeft, count: waiting },
    { value: "chats", label: "Chats", icon: MessagesSquare },
    { value: "tasks", label: "Tasks", icon: List },
  ];
  const close = () => setSheet(undefined);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <TopBar
        walkers={walkers}
        paused={!focused || Boolean(sheet)}
        leading={
          <Press accessibilityLabel="Account and settings" hitSlop={9} wash="rounded-full bg-control-active" className="ml-1" onPress={() => navigation.navigate("Settings")}>
            <Avatar id="me" name="You" size="sm" />
          </Press>
        }
        trailing={<IconButton label="Search" icon={Search} onPress={() => setSheet("search")} />}
      />
      <View className="flex-1">
        <Pane shown={tab === "work"}><WorkScreen returns={returns} onNew={() => setSheet("new")} /></Pane>
        <Pane shown={tab === "chats"}><EmptyState title="Chats aren't built yet" /></Pane>
        <Pane shown={tab === "tasks"}><EmptyState title="Tasks aren't built yet" /></Pane>
      </View>
      <TabBar
        items={tabs}
        value={tab}
        onChange={setTab}
        onReselect={() => setReturns((count) => count + 1)}
        // Chats and tasks can't be made until their screens exist.
        action={{ label: news[tab], icon: Plus, disabled: tab !== "work", onPress: () => setSheet("new") }}
      />
      <SearchSheet open={sheet === "search"} onClose={close} />
      <NewConversationSheet
        open={sheet === "new"}
        onClose={close}
        onStarted={(id) => navigation.navigate("Conversation", { id })}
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
