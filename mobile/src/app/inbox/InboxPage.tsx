import { EmptyState, IconButton, Notice, PageTitle, SectionHeading, useTabBarRoom } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { Settings2 } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { useShallow } from "zustand/react/shallow";
import { askedOf } from "@/features/bots/botNews";
import { EndedRow } from "@/features/bots/EndedRow";
import { useOpenQuestions } from "@/features/bots/openQuestions";
import { QuestionBlock } from "@/features/bots/QuestionBlock";
import { useAccount } from "@/state/accountStore";
import { useBots } from "@/state/botStore";
import { useChats } from "@/state/chatStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useShared } from "@/state/sharedStore";
import { useStore } from "@/state/store";
import type { Conversation } from "@/state/types";
import { useOpened } from "@/app/shell/opened";
import type { PagesNavigation } from "@/app/shell/pages";
import { Invitations } from "@/features/spaces/Invitations";
import { ConversationRow } from "@/features/build/ConversationRow";
import { TransferAsk } from "./TransferAsk";
import { useActivity, useInboxCount, useTransfers, useWaitingChats } from "./useInbox";
import { WaitingChat } from "./WaitingChat";

/** What waits for the person from every Space, answered where it stands, then what agents are doing and what they finished today. */
export function InboxPage({ returns }: { returns: number }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const room = useTabBarRoom();
  const scroller = useRef<ScrollViewInstance>(null);
  const { loaded, problem: unread, loadAll } = useStore(useShallow((state) => ({ loaded: state.loaded, problem: state.problem, loadAll: state.loadAll })));
  const { waiting, questions, problem, load, markSeen } = useBots(
    useShallow((state) => ({ waiting: state.waiting, questions: state.questions, problem: state.problem, load: state.load, markSeen: state.markSeen })),
  );
  const asked = useOpenQuestions(askedOf(waiting, questions));
  const endedBots = waiting.filter((item) => item.kind === "finished" || item.kind === "failed");
  const chats = useWaitingChats();
  const transfers = useTransfers();
  const devices = useDeviceTrust((state) => state.confirmations.filter((item) => item.state === "pending").length);
  const count = useInboxCount();
  const [now] = useState(() => Date.now());
  const { working, ended } = useActivity(now);
  const unconfirmed = useAccount((state) => state.unconfirmed);

  const spaceIds = useChats((state) => state.spaces.map((space) => space.id).join(" "));
  useEffect(() => {
    for (const id of spaceIds.split(" ").filter(Boolean)) void useShared.getState().loadSpaceTransfers(id);
  }, [spaceIds]);
  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);

  const open = (id: string) => navigation.navigate("Conversation", { id });
  const rows = (title: string, items: readonly Conversation[]) =>
    items.length ? (
      <View>
        <SectionHeading title={title} count={items.length} />
        {items.map((item) => <ConversationRow key={item.id} conversation={item} active={opened.is("Conversation", { id: item.id })} onPress={() => open(item.id)} />)}
      </View>
    ) : null;
  return (
    <ScrollView ref={scroller} keyboardShouldPersistTaps="handled" automaticallyAdjustKeyboardInsets contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }} className="flex-1">
      <PageTitle title="Inbox" actions={<IconButton label="Notification settings" icon={Settings2} onPress={() => navigation.navigate("Notifications")} />} />
      {unread && !unconfirmed ? <Notice tone="error" message={unread} action={{ label: "Try again", onPress: () => void loadAll() }} className="mx-3 my-2" /> : null}
      {problem && !unconfirmed ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void load() }} className="mx-3 my-2" /> : null}
      {unconfirmed ? (
        <Notice
          message="Connect your computer to see what your agents ask."
          action={{ label: "Connect", onPress: () => navigation.navigate("ConfirmPhone") }}
          className="mx-3 my-2"
        />
      ) : null}
      {count ? <SectionHeading title="Needs you" count={count} /> : null}
      {devices ? (
        <Notice
          message={`${devices} new ${devices === 1 ? "device waits" : "devices wait"} for you to confirm.`}
          action={{ label: "Review", onPress: () => navigation.navigate("DeviceTrust") }}
          className="mx-3 mb-2"
        />
      ) : null}
      {chats.map((item) => <WaitingChat key={item.id} conversation={item} onOpen={() => open(item.id)} />)}
      <View className="gap-2">
        {asked.map((question) => <QuestionBlock key={question.id} question={question} onOpen={question.session_id ? () => open(question.session_id) : undefined} />)}
        <View className="px-3"><Invitations /></View>
        {transfers.map((transfer) => (
          <TransferAsk key={transfer.id} transfer={transfer} onOpen={() => navigation.navigate("SharedWorkspace", { spaceId: transfer.space_id, id: transfer.workspace_id })} />
        ))}
      </View>
      {endedBots.map((item) => (
        <EndedRow
          key={item.id}
          item={item}
          onPress={() => {
            markSeen(item);
            open(item.conversation_id || item.session_id);
          }}
        />
      ))}
      {rows("Working", working)}
      {rows("Finished today", ended)}
      {count || unconfirmed || working.length || ended.length || unread || problem || !loaded ? null : (
        <EmptyState title="You’re all caught up" line="What your agents ask, and what they finish, shows here." />
      )}
    </ScrollView>
  );
}
