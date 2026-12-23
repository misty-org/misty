import {
  ActionSheet,
  afterSheet,
  ChannelDivider,
  ChannelWelcome,
  ComposerContext,
  Icon,
  IconButton,
  JumpToLatest,
  KeyboardPage,
  MessageComposer,
  MessageSheet,
  Notice,
  RoleDot,
  SuggestionRows,
  TypingLine,
  keyboardDismissMode,
  type MessageTool,
} from "@misty/ui-native";
import type { SpacePermission } from "@misty/work/spaces/role_types";
import { goesOn, isSameDay } from "@misty/work/spaces/message_groups";
import { MAX_CHAT_ATTACHMENTS } from "@misty/work/spaces/upload_limits";
import { dayName } from "@misty/work/time/days";
import { useNavigation } from "@react-navigation/native";
import * as Clipboard from "expo-clipboard";
import { Copy, Hash, Library, MessagesSquare, Pencil, Pin, PinOff, Plus, Reply, Trash2 } from "lucide-react-native";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { FlatList, View, type FlatListInstance, type TextInputInstance } from "react-native";
import { chatName, isDirect, me, messageLine, othersIn, useChats, useMessages } from "@/model/chat_store";
import type { Chat, Message, MessageFile } from "@/model/chat_types";
import { useDraftFiles } from "@/model/draft_files";
import { useLibrary } from "@/model/library_store";
import { useNameColors, useSpace } from "@/model/space_store";
import { DraftFiles, useFilePicks, useFilesOf } from "@/files/DraftFiles";
import type { PagesNavigation } from "@/shell/pages";
import { ChatFace, Face, aboutPerson } from "./Face";
import { LibraryPickSheet } from "./LibraryPickSheet";
import { titleOf } from "@/library/kinds";
import { MessageRow } from "./MessageRow";
import { PersonSheet } from "./PersonSheet";
import { askedFor, withMention } from "./mention";

type Entry =
  | { type: "day"; id: string; label: string }
  | { type: "new"; id: string }
  | { type: "replies"; id: string; count: number }
  | { type: "message"; id: string; message: Message; grouped: boolean };

/** The history as rows, newest first, since the list is drawn from the bottom up. */
function entriesOf(messages: readonly Message[], newFrom: string | undefined, root: Message | undefined): Entry[] {
  const entries: Entry[] = [];
  let before: Message | undefined;
  for (const message of root ? [root, ...messages] : messages) {
    let broken = !before;
    if (before === root && root) {
      entries.push({ type: "replies", id: "replies", count: messages.length });
      broken = true;
    } else if (!before || !isSameDay(before.at, message.at)) {
      if (!root) entries.push({ type: "day", id: `day-${message.id}`, label: dayName(message.at) });
      broken = true;
    }
    if (message.id === newFrom) {
      entries.push({ type: "new", id: "new" });
      broken = true;
    }
    const grouped =
      !broken &&
      !message.draft &&
      !before?.draft &&
      goesOn(before && { author: before.authorId, at: before.at }, { author: message.authorId, at: message.at, reply: Boolean(message.replyTo) });
    entries.push({ type: "message", id: message.id, message, grouped });
    before = message;
  }
  return entries.reverse();
}

/** A chat's history and its message box. With `root` it is that message's thread. */
export function ChatView({ chat, root, messageId }: { chat: Chat; root?: Message; messageId?: string }) {
  const navigation = useNavigation<PagesNavigation>();
  const people = useChats((state) => state.people);
  const all = useChats((state) => state.messages);
  const key = root?.id ?? chat.id;
  const text = useChats((state) => state.drafts[key] ?? "");
  const typing = useChats((state) => state.typing[key]);
  const { send, edit, remove, react, read, setDraft, setPinned } = useChats.getState();
  const messages = useMessages(chat.id, root?.id);
  const list = useRef<FlatListInstance>(null);
  const input = useRef<TextInputInstance>(null);

  // Where the unread messages began when the chat opened. Reading them must not move the line.
  const [newFrom, setNewFrom] = useState(() =>
    root || !chat.unread
      ? undefined
      : messages.filter((item) => item.authorId !== me && !item.draft).at(-chat.unread)?.id,
  );
  const [answering, setAnswering] = useState<Message>();
  const [editing, setEditing] = useState<{ message: Message; text: string }>();
  const [held, setHeld] = useState<{ message: Message; open: boolean }>();
  const [personId, setPersonId] = useState<string>();
  const [found, setFound] = useState<string>();
  const [away, setAway] = useState(false);
  const [adding, setAdding] = useState<"menu" | "library">();
  const [libraryIds, setLibraryIds] = useState<string[]>([]);
  const files = useFilesOf(key);
  const picks = useFilePicks(key, MAX_CHAT_ATTACHMENTS - libraryIds.length);
  const colors = useNameColors(chat.spaceId);
  const library = useLibrary((state) => state.files);

  useEffect(() => {
    if (!root) read(chat.id);
  }, [chat.id, chat.unread, read, root]);

  const entries = useMemo(() => entriesOf(messages, newFrom, root), [messages, newFrom, root]);
  const latest = useRef(entries);
  latest.current = entries;

  const replies = useMemo(() => {
    const threads = new Map<string, Message[]>();
    if (!root)
      for (const item of all)
        if (item.threadOf && item.chatId === chat.id && !item.draft)
          threads.set(item.threadOf, [...(threads.get(item.threadOf) ?? []), item]);
    return threads;
  }, [all, chat.id, root]);

  const inside = useMemo(() => people.filter((person) => chat.memberIds.includes(person.id)), [chat.memberIds, people]);
  const record = useSpace(chat.spaceId);
  const roles = useMemo(() => (isDirect(chat) ? [] : (record?.roles ?? []).filter((role) => role.mentionable && !role.is_default)), [chat, record]);
  const mentions = useMemo(() => [...inside, ...roles].map((item) => item.name), [inside, roles]);
  const allowed = record?.conversations.find((item) => item.id === chat.id)?.permissions;
  const may = (permission: SpacePermission) => !allowed || allowed.includes(permission);

  const jump = useCallback((id: string) => {
    const index = latest.current.findIndex((entry) => entry.id === id);
    if (index < 0) return;
    list.current?.scrollToIndex({ index, viewPosition: 0.5 });
    setFound(id);
  }, []);
  useEffect(() => {
    if (!found) return;
    const timer = setTimeout(() => setFound(undefined), 1600);
    return () => clearTimeout(timer);
  }, [found]);
  useEffect(() => {
    if (!messageId) return;
    const timer = setTimeout(() => jump(messageId), 350);
    return () => clearTimeout(timer);
  }, [jump, messageId]);

  const answer = useCallback((message: Message) => {
    setEditing(undefined);
    setAnswering(message);
    input.current?.focus();
  }, []);
  const hold = useCallback((message: Message) => setHeld({ message, open: true }), []);
  const openThread = useCallback((id: string) => navigation.navigate("Thread", { id }), [navigation]);

  const written = editing?.text ?? text;
  const write = (value: string) => (editing ? setEditing({ ...editing, text: value }) : setDraft(key, value));
  const submit = () => {
    const said = written.trim();
    if (editing) {
      if (!said) return;
      edit(editing.message.id, said);
      setEditing(undefined);
      return;
    }
    const attachments = files.map(({ id, name, mime, size, uri }): MessageFile => ({ id, name, mime, size, uri }));
    send(chat.id, said, { replyTo: answering?.id, threadOf: root?.id, ...(attachments.length ? { attachments } : {}), ...(libraryIds.length ? { libraryIds } : {}) });
    setDraft(key, "");
    useDraftFiles.getState().put(key, []);
    setLibraryIds([]);
    setAnswering(undefined);
    setNewFrom(undefined);
    list.current?.scrollToOffset({ offset: 0 });
  };

  const asked = askedFor(written);
  // People can mention each other, but only their own Bots.
  const suggested =
    asked === undefined
      ? []
      : inside
          .filter((person) => person.id !== me && (!person.ownerId || person.ownerId === me) && person.name.toLowerCase().startsWith(asked))
          .slice(0, 4);

  const suggestedRoles = asked === undefined ? [] : roles.filter((role) => role.name.toLowerCase().startsWith(asked)).slice(0, 2);

  const openFile = useCallback(({ id, name: called, size, uri }: MessageFile) => navigation.navigate("Attachment", { id, name: called, size, uri }), [navigation]);
  const openLibrary = useCallback((id: string) => navigation.navigate("File", { id }), [navigation]);
  const toolsFor = (message: Message): MessageTool[] => {
    const mine = message.authorId === me;
    return [
      { id: "reply", label: "Reply", icon: Reply, onSelect: () => afterSheet(() => answer(message)) },
      ...(mine
        ? [{
            id: "edit",
            label: "Edit",
            icon: Pencil,
            onSelect: () =>
              afterSheet(() => {
                setAnswering(undefined);
                setEditing({ message, text: message.text });
                input.current?.focus();
              }),
          }]
        : []),
      ...(root
        ? []
        : [{
            id: "thread",
            label: replies.has(message.id) ? "Open thread" : "Create thread",
            icon: MessagesSquare,
            onSelect: () => openThread(message.id),
          }]),
      ...(may("messages.pin") ? [{
        id: "pin",
        label: message.pinned ? "Unpin" : "Pin",
        icon: message.pinned ? PinOff : Pin,
        onSelect: () => setPinned(message.id, !message.pinned),
      }] : []),
      { id: "copy", label: "Copy", icon: Copy, onSelect: () => void Clipboard.setStringAsync(message.text) },
      // The message a thread hangs from is deleted in its channel, not from inside the thread.
      ...((mine || (allowed && may("messages.manage"))) && message.id !== root?.id
        ? [{ id: "delete", label: "Delete", icon: Trash2, danger: true, onSelect: () => remove(message.id) }]
        : []),
    ];
  };

  const name = chatName(chat, people);
  const others = othersIn(chat, people);
  const activeId = editing?.message.id ?? answering?.id ?? found;
  const writers = (typing ?? []).map((id) => people.find((person) => person.id === id)?.name).filter(Boolean);
  const context = editing?.message ?? answering;

  return (
    <>
      <KeyboardPage
        foot={
          <>
            <TypingLine label={writers.length ? `${writers.join(" and ")} ${writers.length > 1 ? "are" : "is"} writing` : undefined} />
            {picks.problem ? <Notice tone="error" message={picks.problem} className="mx-3 mb-2" /> : null}
            <SuggestionRows
              items={[
                ...suggested.map((person) => ({
                  id: person.id,
                  mark: <Face person={person} size="sm" presence />,
                  label: person.name,
                  line: aboutPerson(person, people),
                })),
                ...suggestedRoles.map((role) => ({ id: role.id, mark: <RoleDot color={role.color} />, label: role.name, line: "Everyone with this role" })),
              ]}
              onPick={(id) => {
                const picked = [...people, ...roles].find((item) => item.id === id);
                if (picked) write(withMention(written, picked.name));
              }}
            />
            {may("messages.write") ? (
              <MessageComposer
                inputRef={input}
                value={written}
                onChangeText={write}
                prompt={root ? "Reply in thread" : `Message ${isDirect(chat) ? name : `#${name}`}`}
                onSend={submit}
                sendLabel={editing ? "Save" : "Send"}
                ready={!editing && files.length + libraryIds.length > 0}
                held={!editing && files.some((file) => file.state !== "ready")}
                leading={editing || !may("attachments.upload") ? undefined : <IconButton label="Add" icon={Plus} onPress={() => setAdding("menu")} />}
                context={
                  <>
                    {context ? (
                      <ComposerContext
                        label={editing ? "Editing" : `Replying to ${people.find((person) => person.id === context.authorId)?.name}`}
                        text={messageLine(context)}
                        onCancel={() => {
                          setAnswering(undefined);
                          setEditing(undefined);
                        }}
                      />
                    ) : null}
                    {editing ? null : <DraftFiles draft={key} />}
                    {editing ? null : libraryIds.map((id) => (
                      <ComposerContext key={id} label="From the library" text={titleOf(library.find((file) => file.id === id)?.name ?? "")} onCancel={() => setLibraryIds((now) => now.filter((each) => each !== id))} />
                    ))}
                  </>
                }
              />
            ) : (
              <Notice message="You can’t send messages in this channel." className="mx-3" />
            )}
          </>
        }
      >
        <View className="flex-1">
          <FlatList
            ref={list}
            inverted
            data={entries}
            keyExtractor={(entry) => entry.id}
            initialNumToRender={24}
            keyboardDismissMode={keyboardDismissMode}
            keyboardShouldPersistTaps="handled"
            contentContainerClassName="pt-2"
            maintainVisibleContentPosition={{ minIndexForVisible: 0, autoscrollToTopThreshold: 90 }}
            scrollEventThrottle={64}
            onScroll={(event) => setAway(event.nativeEvent.contentOffset.y > 450)}
            onScrollToIndexFailed={({ index, averageItemLength }) => {
              list.current?.scrollToOffset({ offset: index * averageItemLength });
              setTimeout(() => list.current?.scrollToIndex({ index, viewPosition: 0.5 }), 120);
            }}
            ListFooterComponent={
              root ? undefined : (
                <ChannelWelcome
                  mark={
                    isDirect(chat) ? (
                      others.length === 1 ? <Face person={others[0]!} size="xl" /> : <ChatFace chat={chat} people={people} />
                    ) : (
                      <Icon icon={Hash} size={40} color="cream-muted" />
                    )
                  }
                  title={isDirect(chat) ? name : `Welcome to #${name}`}
                  line={chat.topic ?? "This is the start of the conversation."}
                />
              )
            }
            renderItem={({ item }) => {
              if (item.type === "day") return <ChannelDivider label={item.label} />;
              if (item.type === "new") return <ChannelDivider kind="new" label="New" />;
              if (item.type === "replies") return <ChannelDivider label={`${item.count} ${item.count === 1 ? "reply" : "replies"}`} />;
              return (
                <MessageRow
                  message={item.message}
                  grouped={item.grouped}
                  active={item.id === activeId}
                  mentions={mentions}
                  replies={replies.get(item.id)}
                  onReply={answer}
                  onHold={hold}
                  onPerson={setPersonId}
                  onThread={openThread}
                  onJump={jump}
                  onFile={openFile}
                  onLibrary={openLibrary}
                  nameColor={colors.get(item.message.authorId)}
                />
              );
            }}
          />
          <JumpToLatest shown={away} onPress={() => list.current?.scrollToOffset({ offset: 0 })} />
        </View>
      </KeyboardPage>
      <MessageSheet
        open={Boolean(held?.open)}
        onClose={() => setHeld((now) => now && { ...now, open: false })}
        onReact={(emoji) => held && react(held.message.id, emoji)}
        tools={held ? toolsFor(held.message) : []}
      />
      <ActionSheet
        open={adding === "menu"}
        onClose={() => setAdding(undefined)}
        label="Add"
        rows={[...picks.rows, { label: "Library file", icon: Library, onPress: () => afterSheet(() => setAdding("library")) }]}
      />
      <LibraryPickSheet spaceId={chat.spaceId} open={adding === "library"} picked={libraryIds} most={MAX_CHAT_ATTACHMENTS - files.length} onClose={() => setAdding(undefined)} onPick={setLibraryIds} />
      <PersonSheet personId={personId} onClose={() => setPersonId(undefined)} />
    </>
  );
}
