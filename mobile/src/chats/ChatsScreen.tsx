import { channelAudience } from "@misty/work/spaces/channel_audience";
import { channelLayout } from "@misty/work/spaces/channel_layout";
import type { SpaceChannelCategory } from "@misty/work/spaces/conversation_types";
import { useCallStore } from "@misty/work/calls/call_store";
import { useCallSpeaking } from "@misty/work/calls/voice_channels";
import { spaceCan } from "@misty/work/spaces/space_rights";
import type { SpaceInvitation } from "@misty/work/spaces/space_types";
import { isJoinPending } from "@misty/work/spaces/spaces_api";
import {
  ActionSheet,
  afterSheet,
  Button,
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
  Text,
  useTabBarRoom,
} from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Bell, BellOff, CheckCheck, CirclePlus, EyeOff, FolderPlus, Hash, Pencil, Plus, Settings2, ShieldCheck, Trash2, UserPlus, Volume2 } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { VoiceLobbySheet } from "@/calls/VoiceLobbySheet";
import { useDoing } from "@/model/asked";
import { useVoicePresence, watchVoicePresence } from "@/model/call_store";
import { useNotices } from "@/model/notice_store";
import { chatName, isDirect, me, messageLine, unreadIn, useChats } from "@/model/chat_store";
import { defaultChatId, type Chat, type Message } from "@/model/chat_types";
import { spaceApi, useSpace, useSpaces } from "@/model/space_store";
import { NameSheet } from "@/shell/NameSheet";
import type { PagesNavigation } from "@/shell/pages";
import { InviteSheet } from "@/spaces/InviteSheet";
import { NewSpaceSheet } from "@/spaces/NewSpaceSheet";
import { ChatFace, Faces } from "./Face";
import { shortTime } from "./time";

type List = "channels" | "direct";

/** The open Space's channels, and the direct messages in it. */
export function ChatsScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { spaces, spaceId, chats, people, messages, openSpace, read, setMuted } = useChats();
  const mutedSpaces = useNotices((state) => state.mutedSpaces);
  const [list, setList] = useState<List>("channels");
  const [picking, setPicking] = useState(false);
  const [folded, setFolded] = useState<string[]>([]);
  const [heldId, setHeldId] = useState<string>();
  const [holding, setHolding] = useState(false);
  const [voiceId, setVoiceId] = useState<string>();
  const inVoice = useVoicePresence((state) => state.bySpace[spaceId]) ?? {};
  // Only a call this phone is in tells who is speaking.
  const callId = useCallStore((state) => state.active?.place.channelId);
  const speaking = useCallSpeaking();
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();
  const record = useSpace(spaceId);
  const { records, invitations, problem, load, change } = useSpaces();
  const { doing, problem: failed, run } = useDoing();
  const [sheet, setSheet] = useState<"newSpace" | "invite" | "newCategory" | "renameCategory" | "deleteCategory" | "deleteChannel" | "renameMain">();
  const [category, setCategory] = useState<SpaceChannelCategory>();
  const [managing, setManaging] = useState(false);
  const [waiting, setWaiting] = useState<string>();
  useEffect(() => void load(), [load]);
  useEffect(() => (spaceId ? watchVoicePresence(spaceId) : undefined), [spaceId]);

  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);

  const last = useMemo(() => {
    const found = new Map<string, Message>();
    for (const item of messages)
      if (!item.threadOf && !item.draft && item.at >= (found.get(item.chatId)?.at ?? 0)) found.set(item.chatId, item);
    return found;
  }, [messages]);

  const here = chats.filter((item) => item.spaceId === spaceId);
  const channels = here.filter((item) => !isDirect(item));
  const byId = new Map(channels.map((item) => [item.id, item]));
  const layout = channelLayout(record?.conversations.filter((item) => channelAudience(item) === "space") ?? [], record?.categories ?? []);
  const main = byId.get(defaultChatId(spaceId));
  const manages = Boolean(record && spaceCan(record.space, "channels.manage"));
  const invites = Boolean(record && spaceCan(record.space, "space.invite"));
  const directs = here
    .filter(isDirect)
    .sort((a, b) => (last.get(b.id)?.at ?? Infinity) - (last.get(a.id)?.at ?? Infinity));
  const held = chats.find((item) => item.id === heldId);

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
        mark={<Icon icon={Hash} color={chat.unread && !chat.muted ? "cream-bright" : "cream-muted"} />}
        label={chat.name}
        unread={chat.unread}
        muted={chat.muted}
        onPress={() => open(chat.id)}
        onLongPress={() => hold(chat.id)}
      />
    );
  };

  const direct = (chat: Chat) => {
    const message = last.get(chat.id);
    const author = message && (message.authorId === me ? "You" : chat.kind === "group" ? people.find((person) => person.id === message.authorId)?.name.split(" ")[0] : undefined);
    return (
      <ChatRow
        key={chat.id}
        face={<ChatFace chat={chat} people={people} />}
        name={chatName(chat, people)}
        line={message ? `${author ? `${author}: ` : ""}${messageLine(message)}` : "Nothing said yet"}
        when={message && shortTime(message.at)}
        unread={chat.unread}
        muted={chat.muted}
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
  const newChannel = (categoryId?: string) => navigation.navigate("ChannelEditor", { spaceId, categoryId });
  const answer = (invitation: SpaceInvitation, accept: boolean) =>
    void run(invitation.id, async () => {
      const said: unknown = await change(() => spaceApi.respondInvite(invitation.id, accept));
      if (!accept) return;
      if (isJoinPending(said)) setWaiting(invitation.space_name);
      else openSpace((said as { id?: string }).id ?? invitation.space_id);
    });
  const close = () => setSheet(undefined);
  const wrong = failed ?? (record ? problem : undefined);
  const isMain = heldId === defaultChatId(spaceId);

  return (
    <>
      <ScrollView ref={scroller} contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }} className="flex-1">
        <PageTitle title={spaces.find((item) => item.id === spaceId)?.name ?? "Chats"} onPress={() => setPicking(true)} />
        <View className="px-4 pt-2 pb-1">
          <ChoiceGroup
            label="Show"
            value={list}
            onChange={setList}
            options={[
              { value: "channels", label: "Channels", count: list === "direct" ? unreadIn(channels) : 0 },
              { value: "direct", label: "Direct Messages", count: list === "channels" ? unreadIn(directs) : 0 },
            ]}
          />
        </View>
        {wrong ? <Notice tone="error" message={wrong} action={failed ? undefined : { label: "Try again", onPress: () => void load() }} className="mx-3 mt-2" /> : null}
        {waiting ? <Notice message={`Your request to join ${waiting} waits for an admin’s approval.`} className="mx-3 mt-2" /> : null}
        {invitations.map((invitation) => (
          <View key={invitation.id} className="mx-3 mt-2 gap-2.5 rounded-xl bg-row-hover px-3.5 py-3">
            <Text>{`${invitation.inviter_name || "Someone"} invited you to ${invitation.space_name}`}</Text>
            <View className="flex-row gap-2">
              <Button label="Decline" variant="quiet" disabled={Boolean(doing)} onPress={() => answer(invitation, false)} />
              <Button label="Join" variant="primary" busy={doing === invitation.id} disabled={Boolean(doing)} onPress={() => answer(invitation, true)} />
            </View>
          </View>
        ))}
        {!record ? (
          records && !problem ? (
            <EmptyState title="You’re not in a Space yet" action={{ label: "New Space", onPress: () => setSheet("newSpace") }} />
          ) : (
            <PaneLoading label="Opening your Spaces" problem={problem} onRetry={() => void load()} />
          )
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
                  onToggle={() => setFolded(open ? [...folded, item.id] : folded.filter((id) => id !== item.id))}
                  onLongPress={manages ? () => manage(item) : undefined}
                  end={manages ? <IconButton label={`New channel in ${item.name}`} icon={Plus} onPress={() => newChannel(item.id)} /> : undefined}
                >
                  {rows.filter((each) => open || (each.unread && !each.muted)).map(channel)}
                </NavGroup>
              );
            })}
            {manages && !layout.categories.length ? (
              <View className="pt-1">
                <NavRow mark={<Icon icon={Plus} color="cream-muted" />} label="New channel" onPress={() => newChannel()} />
              </View>
            ) : null}
          </>
        ) : directs.length ? (
          <View className="pt-1">{directs.map(direct)}</View>
        ) : (
          <EmptyState title="No direct messages yet" action={{ label: "New message", onPress: onNew }} />
        )}
      </ScrollView>
      <ActionSheet
        open={picking}
        onClose={() => setPicking(false)}
        label="Spaces"
        rows={[...spaces.map((space) => {
          const unread = unreadIn(chats.filter((item) => item.spaceId === space.id), mutedSpaces);
          return {
            label: space.name,
            detail: unread ? `${unread} unread` : undefined,
            selected: space.id === spaceId,
            onPress: () => openSpace(space.id),
          };
        }),
        ...(record
          ? [
              { label: "Space settings", icon: Settings2, onPress: () => navigation.navigate("Space", { id: spaceId }) },
              ...(invites ? [{ label: "Invite people", icon: UserPlus, onPress: () => next("invite") }] : []),
              ...(manages
                ? [
                    { label: "New channel", icon: Plus, onPress: () => newChannel() },
                    { label: "New category", icon: FolderPlus, onPress: () => next("newCategory") },
                  ]
                : []),
            ]
          : []),
        { label: "New Space", icon: CirclePlus, onPress: () => next("newSpace") }]}
      />
      <ActionSheet
        open={holding}
        onClose={() => setHolding(false)}
        label={held ? chatName(held, people) : "Chat"}
        rows={
          held
            ? [
                ...(held.unread ? [{ label: "Mark as read", icon: CheckCheck, onPress: () => read(held.id) }] : []),
                held.muted
                  ? { label: "Unmute", icon: Bell, onPress: () => setMuted(held.id, false) }
                  : { label: "Mute", icon: BellOff, onPress: () => setMuted(held.id, true) },
                ...(invites && !isDirect(held) ? [{ label: "Invite people", icon: UserPlus, onPress: () => next("invite") }] : []),
                ...(isDirect(held) ? [{ label: "Close chat", icon: EyeOff, onPress: () => void run(held.id, () => change(() => spaceApi.hideConversation(spaceId, held.id))) }] : []),
                ...(manages && isMain ? [{ label: "Rename channel", icon: Pencil, onPress: () => next("renameMain") }] : []),
                ...(manages && !isMain && !isDirect(held)
                  ? [
                      { label: "Edit channel", icon: Pencil, onPress: () => navigation.navigate("ChannelEditor", { spaceId, id: held.id }) },
                      ...(record?.space.is_personal ? [] : [{ label: "Channel access", icon: ShieldCheck, onPress: () => navigation.navigate("ChannelAccess", { spaceId, id: held.id }) }]),
                      { label: "Delete channel", icon: Trash2, danger: true, onPress: () => next("deleteChannel") },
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
          ...(category?.default ? [] : [{ label: "Delete category", icon: Trash2, danger: true, onPress: () => next("deleteCategory") }]),
        ]}
      />
      <NewSpaceSheet open={sheet === "newSpace"} onClose={close} />
      <InviteSheet spaceId={spaceId} open={sheet === "invite"} onClose={close} />
      <NameSheet open={sheet === "newCategory"} onClose={close} title="New category" confirm="Create" onConfirm={(name) => change(() => spaceApi.createCategory(spaceId, name))} />
      <NameSheet open={sheet === "renameCategory"} onClose={close} title="Rename category" start={category?.name} confirm="Save" onConfirm={(name) => change(() => spaceApi.updateCategory(spaceId, category?.id ?? "", { name }))} />
      <NameSheet open={sheet === "renameMain"} onClose={close} title="Rename channel" start={main?.name} confirm="Save" onConfirm={(name) => change(() => spaceApi.renameGeneralChannel(spaceId, name))} />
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
    </>
  );
}
