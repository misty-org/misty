import { channelAudience } from "@misty/live/spaces/channelAudience";
import { channelLayout } from "@misty/live/spaces/channelLayout";
import type { SpaceChannelCategory } from "@misty/live/spaces/conversationTypes";
import { useCallStore } from "@misty/live/calls/callStore";
import { useCallSpeaking } from "@misty/live/calls/voiceChannels";
import { spaceCan } from "@misty/live/spaces/spaceRights";
import {
  ActionSheet,
  afterSheet,
  ChatRow,
  ChoiceGroup,
  ConfirmSheet,
  EmptyState,
  Icon,
  IconButton,
  NavGroup,
  NavRow,
  Notice,
  PageTitle,
  PaneLoading,
  useTabBarRoom,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import {
  Bell,
  BellOff,
  CheckCheck,
  Ellipsis,
  EyeOff,
  FolderPlus,
  Hash,
  Pencil,
  Plus,
  ShieldCheck,
  Trash2,
  UserPlus,
  Volume2,
} from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { VoiceLobbySheet } from "@/features/spaces/calls/VoiceLobbySheet";
import { useDoing } from "@/state/asked";
import { useVoicePresence, watchVoicePresence } from "@/state/callStore";
import { chatName, isDirect, me, messageLine, unreadIn, useChats } from "@/state/chatStore";
import { defaultChatId, type Chat, type Message } from "@/state/chatTypes";
import { messageOf } from "@/state/spaceMessage";
import { spaceApi, useSpace, useSpaces } from "@/state/spaceStore";
import { usePermissions } from "@/state/permissionStore";
import { AgentRulesButton } from "@/features/account/permissions/AgentRulesButton";
import { findPlaceRule, placeRuleSummary } from "@/features/account/permissions/PlaceRuleRow";
import { PlaceRuleSheet } from "@/features/account/permissions/RuleRows";
import { NameSheet } from "@/app/shell/NameSheet";
import { useOpened } from "@/app/shell/opened";
import { useShallow } from "zustand/react/shallow";
import type { PagesNavigation } from "@/app/shell/pages";
import { InviteSheet } from "@/features/spaces/InviteSheet";
import { ChatFace, Faces } from "./Face";
import { shortTime } from "./time";

type List = "channels" | "direct";

const EMPTY_VOICE: Record<string, string[]> = {};

/** The Social tab: the open Space's channels, and the direct messages in it. */
export function ChatsScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const { spaceId, chats, people, rows, read, setMuted } = useChats(
    useShallow((state) => ({
      spaceId: state.spaceId,
      chats: state.chats,
      people: state.people,
      rows: state.rows,
      read: state.read,
      setMuted: state.setMuted,
    })),
  );
  const [list, setList] = useState<List>("channels");
  const [adding, setAdding] = useState(false);
  const [folded, setFolded] = useState<string[]>([]);
  const [heldId, setHeldId] = useState<string>();
  const [holding, setHolding] = useState(false);
  const [voiceId, setVoiceId] = useState<string>();
  const inVoice = useVoicePresence((state) => state.bySpace[spaceId]) ?? EMPTY_VOICE;
  // Only a call this phone is in tells who is speaking.
  const callId = useCallStore((state) => state.active?.place.channelId);
  const speaking = useCallSpeaking();
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();
  const record = useSpace(spaceId);
  const { problem, load, change } = useSpaces(
    useShallow((state) => ({ problem: state.problem, load: state.load, change: state.change })),
  );
  const { problem: failed, run } = useDoing();
  const [sheet, setSheet] = useState<
    | "invite"
    | "newCategory"
    | "renameCategory"
    | "deleteCategory"
    | "deleteChannel"
    | "renameMain"
    | "channelRules"
  >();
  const [category, setCategory] = useState<SpaceChannelCategory>();
  const [managing, setManaging] = useState(false);
  useEffect(() => (spaceId ? watchVoicePresence(spaceId) : undefined), [spaceId]);

  useEffect(() => {
    scroller.current?.scrollTo({ y: 0 });
  }, [returns, spaceId]);

  const last = useMemo(
    () =>
      new Map(
        Object.entries(rows).flatMap(([id, list]): [string, Message][] =>
          list.length ? [[id, messageOf(list.at(-1)!)]] : [],
        ),
      ),
    [rows],
  );

  const here = chats.filter((item) => item.spaceId === spaceId);
  const channels = here.filter((item) => !isDirect(item));
  const byId = new Map(channels.map((item) => [item.id, item]));
  const layout = channelLayout(
    record?.conversations.filter((item) => channelAudience(item) === "space") ?? [],
    record?.categories ?? [],
  );
  const main = byId.get(defaultChatId(spaceId));
  const manages = Boolean(record && spaceCan(record.space, "channels.manage"));
  const invites = Boolean(record && spaceCan(record.space, "space.invite"));
  const changed = new Map(
    record?.conversations.map((item) => [item.id, Date.parse(item.updated_at) || 0]),
  );
  const movedAt = (chat: Chat) => last.get(chat.id)?.at ?? changed.get(chat.id) ?? 0;
  const directs = here.filter(isDirect).sort((a, b) => movedAt(b) - movedAt(a));
  // The server lists chats without what was said last, so that is read for the ones at the top.
  const quiet =
    list === "direct"
      ? directs
          .slice(0, 20)
          .filter((chat) => !rows[chat.id])
          .map((chat) => chat.id)
          .join(" ")
      : "";
  useEffect(() => {
    for (const id of quiet.split(" ").filter(Boolean)) void useChats.getState().loadMessages(id);
  }, [quiet]);
  const held = chats.find((item) => item.id === heldId);
  const permits = usePermissions((state) => state.permits[spaceId]);
  const isMain = heldId === defaultChatId(spaceId);
  useEffect(() => {
    if (holding && held && !isDirect(held) && spaceId) void usePermissions.getState().load(spaceId);
  }, [held, holding, spaceId]);
  const channelPlace =
    held && !isDirect(held)
      ? findPlaceRule(permits, "channel", isMain ? "" : held.id, isMain ? held.id : undefined)
      : undefined;

  const open = (id: string) => navigation.navigate("Chat", { id });
  const hold = (id: string) => {
    setHeldId(id);
    setHolding(true);
  };

  const channel = (chat: Chat | undefined) => {
    if (!chat) return null;
    if (chat.kind === "voice") {
      // Whoever is speaking comes first, so their ring is never hidden behind the count.
      const inside = people
        .filter((person) => inVoice[chat.id]?.includes(person.id))
        .sort((a, b) => Number(speaking.includes(b.id)) - Number(speaking.includes(a.id)));
      const names = inside.map((person) => person.name).join(", ");
      return (
        <NavRow
          key={chat.id}
          mark={<Icon icon={Volume2} color="cream-muted" />}
          label={chat.name}
          hint={inside.length ? `voice channel, ${names}` : "voice channel, empty"}
          end={<Faces people={inside} speaking={speaking} label={names} />}
          onPress={() => (callId === chat.id ? navigation.navigate("Call") : setVoiceId(chat.id))}
          onLongPress={manages ? () => hold(chat.id) : undefined}
        />
      );
    }
    return (
      <NavRow
        key={chat.id}
        mark={
          <Icon icon={Hash} color={chat.unread && !chat.muted ? "cream-bright" : "cream-muted"} />
        }
        label={chat.name}
        unread={chat.unread}
        muted={chat.muted}
        active={opened.is("Chat", { id: chat.id })}
        onPress={() => open(chat.id)}
        onLongPress={() => hold(chat.id)}
      />
    );
  };

  const direct = (chat: Chat) => {
    const message = last.get(chat.id);
    const author =
      message &&
      (message.authorId === me
        ? "You"
        : chat.kind === "group"
          ? people.find((person) => person.id === message.authorId)?.name.split(" ")[0]
          : undefined);
    return (
      <ChatRow
        key={chat.id}
        face={<ChatFace chat={chat} people={people} />}
        name={chatName(chat, people)}
        line={
          !message && !rows[chat.id]
            ? undefined
            : message
              ? `${author ? `${author}: ` : ""}${messageLine(message)}`
              : "Nothing said yet"
        }
        when={message && shortTime(message.at)}
        unread={chat.unread}
        muted={chat.muted}
        active={opened.is("Chat", { id: chat.id })}
        onPress={() => open(chat.id)}
        onLongPress={() => hold(chat.id)}
      />
    );
  };

  const manage = (item?: SpaceChannelCategory) => {
    setCategory(item);
    setManaging(true);
  };
  const next = (step: typeof sheet) => afterSheet(() => setSheet(step));
  const newChannel = (categoryId?: string) =>
    navigation.navigate("ChannelEditor", { spaceId, categoryId });
  const close = () => setSheet(undefined);
  const wrong = failed ?? (record ? problem : undefined);

  return (
    <>
      <ScrollView
        ref={scroller}
        contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }}
        className="flex-1"
      >
        <PageTitle
          title="Social"
          actions={
            <>
              <AgentRulesButton page="social" />
              {manages ? (
                <IconButton
                  label="Add a channel or a category"
                  icon={Ellipsis}
                  onPress={() => setAdding(true)}
                />
              ) : null}
            </>
          }
        />
        <View className="px-4 pt-2 pb-1">
          <ChoiceGroup
            label="Show"
            value={list}
            onChange={setList}
            options={[
              {
                value: "channels",
                label: "Channels",
                count: list === "direct" ? unreadIn(channels) : 0,
              },
              {
                value: "direct",
                label: "Direct Messages",
                count: list === "channels" ? unreadIn(directs) : 0,
              },
            ]}
          />
        </View>
        {wrong ? (
          <Notice
            tone="error"
            message={wrong}
            action={failed ? undefined : { label: "Try again", onPress: () => void load() }}
            className="mx-3 mt-2"
          />
        ) : null}
        {!record ? (
          <PaneLoading label="Opening your Spaces" problem={problem} onRetry={() => void load()} />
        ) : list === "channels" ? (
          <>
            <View className="pt-2">
              {channel(main)}
              {layout.loose.map((item) => channel(byId.get(item.id)))}
            </View>
            {layout.categories.map(({ category: item, channels: inside }) => {
              const open = !folded.includes(item.id);
              const rows = inside.flatMap((each) => byId.get(each.id) ?? []);
              if (!rows.length && !manages) return null;
              return (
                <NavGroup
                  key={item.id}
                  title={item.name}
                  open={open}
                  onToggle={() =>
                    setFolded(open ? [...folded, item.id] : folded.filter((id) => id !== item.id))
                  }
                  onLongPress={manages ? () => manage(item) : undefined}
                  end={
                    manages ? (
                      <IconButton
                        label={`New channel in ${item.name}`}
                        icon={Plus}
                        onPress={() => newChannel(item.id)}
                      />
                    ) : undefined
                  }
                >
                  {rows.filter((each) => open || (each.unread && !each.muted)).map(channel)}
                </NavGroup>
              );
            })}
            {manages && !layout.categories.length ? (
              <View className="pt-1">
                <NavRow
                  mark={<Icon icon={Plus} color="cream-muted" />}
                  label="New channel"
                  onPress={() => newChannel()}
                />
              </View>
            ) : null}
          </>
        ) : directs.length ? (
          <View className="pt-1">{directs.map(direct)}</View>
        ) : (
          <EmptyState
            title="No direct messages yet"
            action={{ label: "New message", onPress: onNew }}
          />
        )}
      </ScrollView>
      <ActionSheet
        open={adding}
        onClose={() => setAdding(false)}
        label="Social"
        rows={[
          { label: "New channel", icon: Plus, onPress: () => newChannel() },
          { label: "New category", icon: FolderPlus, onPress: () => next("newCategory") },
        ]}
      />
      <ActionSheet
        open={holding}
        onClose={() => setHolding(false)}
        label={held ? chatName(held, people) : "Chat"}
        rows={
          held
            ? [
                ...(held.unread
                  ? [{ label: "Mark as read", icon: CheckCheck, onPress: () => read(held.id) }]
                  : []),
                held.muted
                  ? { label: "Unmute", icon: Bell, onPress: () => setMuted(held.id, false) }
                  : { label: "Mute", icon: BellOff, onPress: () => setMuted(held.id, true) },
                ...(invites && !isDirect(held)
                  ? [{ label: "Invite people", icon: UserPlus, onPress: () => next("invite") }]
                  : []),
                ...(isDirect(held)
                  ? [
                      {
                        label: "Close chat",
                        icon: EyeOff,
                        onPress: () =>
                          void run(held.id, () =>
                            change(() => spaceApi.hideConversation(spaceId, held.id)),
                          ),
                      },
                    ]
                  : []),
                ...(channelPlace
                  ? [
                      {
                        label: "Agent permits",
                        icon: ShieldCheck,
                        detail: placeRuleSummary(channelPlace.document, channelPlace.place),
                        onPress: () => next("channelRules"),
                      },
                    ]
                  : []),
                ...(manages && isMain
                  ? [{ label: "Rename channel", icon: Pencil, onPress: () => next("renameMain") }]
                  : []),
                ...(manages && !isMain && !isDirect(held)
                  ? [
                      {
                        label: "Edit channel",
                        icon: Pencil,
                        onPress: () =>
                          navigation.navigate("ChannelEditor", { spaceId, id: held.id }),
                      },
                      {
                        label: "Channel access",
                        icon: ShieldCheck,
                        onPress: () =>
                          navigation.navigate("ChannelAccess", { spaceId, id: held.id }),
                      },
                      {
                        label: "Delete channel",
                        icon: Trash2,
                        danger: true,
                        onPress: () => next("deleteChannel"),
                      },
                    ]
                  : []),
              ]
            : []
        }
      />
      <ActionSheet
        open={managing}
        onClose={() => setManaging(false)}
        label={category?.name ?? "Category"}
        rows={[
          { label: "New channel", icon: Plus, onPress: () => newChannel(category?.id) },
          { label: "New category", icon: FolderPlus, onPress: () => next("newCategory") },
          { label: "Rename category", icon: Pencil, onPress: () => next("renameCategory") },
          ...(category?.default
            ? []
            : [
                {
                  label: "Delete category",
                  icon: Trash2,
                  danger: true,
                  onPress: () => next("deleteCategory"),
                },
              ]),
        ]}
      />
      <InviteSheet spaceId={spaceId} open={sheet === "invite"} onClose={close} />
      <NameSheet
        open={sheet === "newCategory"}
        onClose={close}
        title="New category"
        confirm="Create"
        onConfirm={(name) => change(() => spaceApi.createCategory(spaceId, name))}
      />
      <NameSheet
        open={sheet === "renameCategory"}
        onClose={close}
        title="Rename category"
        start={category?.name}
        confirm="Save"
        onConfirm={(name) =>
          change(() => spaceApi.updateCategory(spaceId, category?.id ?? "", { name }))
        }
      />
      <NameSheet
        open={sheet === "renameMain"}
        onClose={close}
        title="Rename channel"
        start={main?.name}
        confirm="Save"
        onConfirm={(name) => change(() => spaceApi.renameGeneralChannel(spaceId, name))}
      />
      <ConfirmSheet
        open={sheet === "deleteCategory"}
        onClose={close}
        title={`Delete “${category?.name ?? ""}”?`}
        body="Its channels move out of it to the top, and keep their messages."
        confirm="Delete"
        danger
        onConfirm={() => change(() => spaceApi.deleteCategory(spaceId, category?.id ?? ""))}
      />
      <ConfirmSheet
        open={sheet === "deleteChannel"}
        onClose={close}
        title={`Delete “${held?.name ?? "this channel"}”?`}
        body="Its messages are deleted for everyone. This can’t be undone."
        confirm="Delete"
        danger
        onConfirm={() => change(() => spaceApi.deleteOrClearConversation(spaceId, heldId ?? ""))}
      />
      <VoiceLobbySheet
        chat={chats.find((item) => item.id === voiceId)}
        onClose={() => setVoiceId(undefined)}
        onJoined={() => {
          setVoiceId(undefined);
          navigation.navigate("Call");
        }}
      />
      {channelPlace ? (
        <PlaceRuleSheet
          spaceId={spaceId}
          document={channelPlace.document}
          place={sheet === "channelRules" ? channelPlace.place : undefined}
          onEdit={(edit) =>
            void usePermissions.getState().change(spaceId, channelPlace.document.page, edit)
          }
          onClose={close}
        />
      ) : null}
    </>
  );
}
