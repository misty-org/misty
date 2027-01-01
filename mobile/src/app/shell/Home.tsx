import {
  EmptyState,
  IconButton,
  MistyMark,
  SpaceButton,
  TabBar,
  TopBar,
  type TabItem,
} from "@misty-ui/mobile";
import { useIsFocused, useNavigation } from "@react-navigation/native";
import { Inbox, MessagesSquare, PanelsTopLeft, Plus, Search } from "lucide-react-native";
import { memo, useCallback, useMemo, useState, type ReactNode } from "react";
import { View } from "react-native";
import { ChatsScreen } from "@/features/spaces/chats/ChatsScreen";
import { NewMessageSheet } from "@/features/spaces/chats/NewMessageSheet";
import { PersonAvatar } from "@/features/spaces/chats/PersonAvatar";
import { InboxPage } from "@/app/inbox/InboxPage";
import { useInboxCount } from "@/app/inbox/useInbox";
import { useAccount, useMe } from "@/state/accountStore";
import { useBots } from "@/state/botStore";
import { unreadIn, useChats, useCurrentSpace } from "@/state/chatStore";
import { useNotices } from "@/state/noticeStore";
import { useSpace, useSpaces } from "@/state/spaceStore";
import { ProfilePage } from "@/features/account/profile/ProfilePage";
import { SearchPage } from "@/app/search/SearchPage";
import { useBack } from "@/app/shell/back";
import { openStart, openTab, useHomeTab, type Tab } from "@/app/shell/homeTab";
import { useBeside, useOpened } from "@/app/shell/opened";
import type { PagesNavigation } from "@/app/shell/pages";
import { SpaceFace } from "@/features/spaces/SpaceFace";
import { SpaceSwitcher } from "@/features/spaces/SpaceSwitcher";
import { NewConversationSheet } from "@/features/build/NewConversationSheet";
import { ConnectFirst } from "@/features/build/ConnectFirst";
import { WorkScreen } from "@/features/build/WorkScreen";

// Home draws again on every change of tab, and as a page opens over it or closes. Its pages don't.
const Build = memo(WorkScreen);
const InboxTab = memo(InboxPage);
const Social = memo(ChatsScreen);
const Find = memo(SearchPage);
const Profile = memo(ProfilePage);

/** Beside the list, until something in it is opened. */
function NothingOpen() {
  return (
    <View className="flex-1 bg-charcoal-bg">
      <EmptyState
        mark={<MistyMark size={36} color="cream-muted" />}
        title="Nothing open"
        line="Choose something in the list to see it here."
      />
    </View>
  );
}

/** The first page. With room for a page beside them, the tabs are in a column of their own and this is what is under every page there. */
export function Home() {
  return useBeside() ? <NothingOpen /> : <HomeLists />;
}

/** The person's work and what waits for them, the open Space's chats, the search and their own page. */
export function HomeLists() {
  const { tab, start } = useHomeTab();
  const opened = useOpened();
  const [sheet, setSheet] = useState<"spaces" | "new">();
  const [returns, setReturns] = useState(0);
  const focused = useIsFocused();
  const navigation = useNavigation<PagesNavigation>();
  const account = useMe();
  const unconfirmed = useAccount((state) => state.unconfirmed);
  const bots = useBots((state) => state.bots);
  const space = useCurrentSpace();
  const spaceId = space?.id ?? "";
  const shown = useSpace(spaceId)?.space ?? space;
  const mutedSpaces = useNotices((state) => state.mutedSpaces);
  const unread = useChats((state) => unreadIn(state.chats, mutedSpaces));
  const elsewhere = useChats((state) =>
    unreadIn(
      state.chats.filter((chat) => chat.spaceId !== spaceId),
      mutedSpaces,
    ),
  );
  const invited = useSpaces((state) => state.invitations.length);
  const waiting = useInboxCount();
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
    { value: "build", label: "Build", icon: PanelsTopLeft },
    { value: "inbox", label: "Inbox", icon: Inbox, count: waiting },
    { value: "social", label: "Social", icon: MessagesSquare, count: unread },
    { value: "search", label: "Search", icon: Search },
    {
      value: "profile",
      label: "Profile",
      face: (
        <PersonAvatar
          id={account.id}
          name={account.username}
          picture={account.picture}
          outline={account.outline}
          size="sm"
        />
      ),
    },
  ];
  const close = () => setSheet(undefined);
  const make = useCallback(() => setSheet("new"), []);
  // Beside an open page, Back is that page's.
  useBack(tab !== start && !opened.any, openStart);
  return (
    <View className="flex-1 bg-charcoal-bg">
      {tab === "search" || tab === "profile" ? null : (
        <TopBar
          walkers={walkers}
          paused={!focused || Boolean(sheet)}
          leading={
            tab !== "social" ? (
              <View className="px-1">
                <MistyMark size={24} />
              </View>
            ) : shown ? (
              <SpaceButton
                face={<SpaceFace space={shown} />}
                name={shown.name}
                waiting={elsewhere + invited}
                onPress={() => setSheet("spaces")}
              />
            ) : null
          }
          trailing={
            tab === "inbox" || (tab === "build" && unconfirmed) ? null : (
              <IconButton
                label={tab === "build" ? "New conversation" : "New message"}
                icon={Plus}
                onPress={make}
              />
            )
          }
        />
      )}
      <View className="flex-1">
        <Pane shown={tab === "build"}>
          {unconfirmed ? <ConnectFirst /> : <Build returns={returns} onNew={make} />}
        </Pane>
        <Pane shown={tab === "inbox"}>
          <InboxTab returns={returns} />
        </Pane>
        <Pane shown={tab === "social"}>
          <Social returns={returns} onNew={make} />
        </Pane>
        <Pane shown={tab === "search"}>
          <Find shown={tab === "search"} returns={returns} />
        </Pane>
        <Pane shown={tab === "profile"}>
          <Profile returns={returns} />
        </Pane>
      </View>
      <TabBar
        items={tabs}
        value={tab}
        onChange={openTab}
        onReselect={() => setReturns((count) => count + 1)}
      />
      <SpaceSwitcher open={sheet === "spaces"} onClose={close} />
      <NewConversationSheet
        open={sheet === "new" && tab === "build"}
        onClose={close}
        onStarted={(id) => navigation.navigate("Conversation", { id })}
      />
      <NewMessageSheet
        open={sheet === "new" && tab === "social"}
        onClose={close}
        onOpen={(id) => navigation.navigate("Chat", { id })}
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
