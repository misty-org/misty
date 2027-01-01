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
  MessageSheet,
  Notice,
  PaneLoading,
  RoleDot,
  Spinner,
  SuggestionRows,
  TypingLine,
  keyboardDismissMode,
  type MessageTool,
} from "@misty-ui/mobile";
import type { SpacePermission } from "@misty/live/spaces/roleTypes";
import { goesOn, isSameDay } from "@misty/live/spaces/messageGroups";
import { MAX_CHAT_ATTACHMENTS } from "@misty/live/spaces/uploadLimits";
import { dayName } from "@misty/core/time/days";
import { useIsFocused, useNavigation } from "@react-navigation/native";
import * as Clipboard from "expo-clipboard";
import {
  Copy,
  Hash,
  Library,
  MessagesSquare,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Reply,
  Trash2,
} from "lucide-react-native";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type Dispatch,
  type RefObject,
  type SetStateAction,
} from "react";
import {
  AppState,
  FlatList,
  View,
  type FlatListInstance,
  type TextInputInstance,
} from "react-native";
import {
  chatName,
  conversationOf,
  isDirect,
  me,
  messageLine,
  othersIn,
  useChats,
  useMessages,
} from "@/state/chatStore";
import type { Chat, Message, MessageFile } from "@/state/chatTypes";
import { useDraftFiles } from "@/state/draftFiles";
import { latest as latestVersion, useLibrary } from "@/state/libraryStore";
import { showViewing } from "@/state/live";
import { useNameColors, useSpace } from "@/state/spaceStore";
import { DraftFiles, useFilePicks, useFilesOf } from "@/app/shell/DraftFiles";
import { MessageBox } from "@/app/shell/MessageBox";
import type { PagesNavigation } from "@/app/shell/pages";
import { ChatFace, Face, aboutPerson, authorOf } from "./Face";
import { EmojiChoice } from "./EmojiChoice";
import { FindInChat } from "./FindInChat";
import { LibraryPickSheet } from "./LibraryPickSheet";
import { titleOf } from "@/features/library/kinds";
import { MessageRow } from "./MessageRow";
import { PersonSheet } from "./PersonSheet";
import { askedFor, withMention } from "./mention";
import { useTypingSignal } from "./typingSignal";

type Entry =
  | { type: "day"; id: string; label: string }
  | { type: "new"; id: string }
  | { type: "replies"; id: string; count: number }
  | { type: "message"; id: string; message: Message; grouped: boolean };

/** The history as rows, newest first, since the list is drawn from the bottom up. */
function entriesOf(
  messages: readonly Message[],
  newFrom: string | undefined,
  root: Message | undefined,
): Entry[] {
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
      !message.bySystem &&
      !before?.bySystem &&
      goesOn(before && { author: before.authorId, at: before.at }, {
        author: message.authorId,
        at: message.at,
        reply: Boolean(message.replyTo),
      });
    entries.push({ type: "message", id: message.id, message, grouped });
    before = message;
  }
  return entries.reverse();
}

const noNames: string[] = [];

function ChatComposerFoot({
  chat,
  root,
  draftKey,
  name,
  people,
  inside,
  mine,
  roles,
  inputRef,
  canWrite,
  canUpload,
  editing,
  setEditing,
  answering,
  setAnswering,
  saving,
  files,
  library,
  libraryIds,
  setLibraryIds,
  problem,
  opened,
  picksProblem,
  onDismissProblem,
  onOpenAdd,
  onTellTyping,
  onSubmit,
}: {
  chat: Chat;
  root?: Message;
  draftKey: string;
  name: string;
  people: ReturnType<typeof useChats.getState>["people"];
  inside: ReturnType<typeof useChats.getState>["people"];
  mine: ReturnType<typeof useChats.getState>["people"];
  roles: ReadonlyArray<{ id: string; name: string; color?: string | null }>;
  inputRef: RefObject<TextInputInstance | null>;
  canWrite: boolean;
  canUpload: boolean;
  editing: { message: Message; text: string } | undefined;
  setEditing: Dispatch<SetStateAction<{ message: Message; text: string } | undefined>>;
  answering: Message | undefined;
  setAnswering: Dispatch<SetStateAction<Message | undefined>>;
  saving: boolean;
  files: ReturnType<typeof useFilesOf>;
  library: ReturnType<typeof useLibrary.getState>["files"];
  libraryIds: string[];
  setLibraryIds: Dispatch<SetStateAction<string[]>>;
  problem: string | undefined;
  opened: boolean;
  picksProblem: string | undefined;
  onDismissProblem: () => void;
  onOpenAdd: () => void;
  onTellTyping: (value: string) => void;
  onSubmit: (written: string) => void;
}) {
  const text = useChats((state) => state.drafts[draftKey] ?? "");
  const typing = useChats((state) => state.typing[chat.id]) ?? noNames;
  const { setDraft } = useChats.getState();

  const written = editing?.text ?? text;
  const write = (value: string) => {
    if (editing) return setEditing({ ...editing, text: value });
    setDraft(draftKey, value);
    onTellTyping(value);
  };
  const asked = askedFor(written);
  // People can mention each other, but only their own Bots.
  const suggested =
    asked === undefined
      ? []
      : [...inside, ...mine]
          .filter((person) => person.id !== me && person.name.toLowerCase().startsWith(asked))
          .slice(0, 4);
  const suggestedRoles =
    asked === undefined
      ? []
      : roles.filter((role) => role.name.toLowerCase().startsWith(asked)).slice(0, 2);
  const writers = (root ? noNames : typing)
    .map((id) => people.find((person) => person.id === id)?.name)
    .filter(Boolean);
  const context = editing?.message ?? answering;

  return (
    <>
      <TypingLine
        label={
          writers.length
            ? `${writers.join(" and ")} ${writers.length > 1 ? "are" : "is"} writing`
            : undefined
        }
      />
      {problem && opened ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "OK", onPress: onDismissProblem }}
          className="mx-3 mb-2"
        />
      ) : null}
      {picksProblem ? <Notice tone="error" message={picksProblem} className="mx-3 mb-2" /> : null}
      <SuggestionRows
        items={[
          ...suggested.map((person) => ({
            id: person.id,
            mark: <Face person={person} size="sm" presence />,
            label: person.name,
            line: aboutPerson(person, people),
          })),
          ...suggestedRoles.map((role) => ({
            id: role.id,
            mark: <RoleDot color={role.color ?? undefined} />,
            label: role.name,
            line: "Everyone with this role",
          })),
        ]}
        onPick={(id) => {
          const picked = [...people, ...roles].find((item) => item.id === id);
          if (picked) write(withMention(written, picked.name));
        }}
      />
      {canWrite ? (
        <MessageBox
          inputRef={inputRef}
          value={written}
          onChangeText={write}
          prompt={root ? "Reply in thread" : `Message ${isDirect(chat) ? name : `#${name}`}`}
          onSend={() => onSubmit(written)}
          sendLabel={editing ? "Save" : "Send"}
          ready={!editing && files.length + libraryIds.length > 0}
          held={saving || (!editing && files.some((file) => file.state !== "ready"))}
          leading={
            editing || !canUpload ? undefined : (
              <IconButton label="Add" icon={Plus} onPress={onOpenAdd} />
            )
          }
          context={
            <>
              {context ? (
                <ComposerContext
                  label={editing ? "Editing" : `Replying to ${authorOf(context, people).name}`}
                  text={messageLine(context)}
                  onCancel={() => {
                    setAnswering(undefined);
                    setEditing(undefined);
                  }}
                />
              ) : null}
              {editing ? null : <DraftFiles draft={draftKey} />}
              {editing
                ? null
                : libraryIds.map((id) => (
                    <ComposerContext
                      key={id}
                      label="From the library"
                      text={titleOf(library.find((file) => file.id === id)?.name ?? "")}
                      onCancel={() => setLibraryIds((now) => now.filter((each) => each !== id))}
                    />
                  ))}
            </>
          }
        />
      ) : (
        <Notice message="You can’t send messages in this channel." className="mx-3" />
      )}
    </>
  );
}

/** A chat's history and its message box. With `root` it is that message's thread. */
export function ChatView({
  chat,
  root,
  messageId,
  finding = false,
  onFound,
}: {
  chat: Chat;
  root?: Message;
  messageId?: string;
  finding?: boolean;
  onFound?: () => void;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const people = useChats((state) => state.people);
  const key = root?.id ?? chat.id;
  const history = useChats((state) => state.history[key]);
  const problem = useChats((state) => state.problems[key]);
  const pins = useChats((state) => state.pins[chat.id]);
  const { send, edit, remove, react, setDraft, setPinned, loadOlder, dismiss } =
    useChats.getState();
  const messages = useMessages(key);
  const list = useRef<FlatListInstance>(null);
  const input = useRef<TextInputInstance>(null);
  const tellTyping = useTypingSignal(root ? undefined : chat);
  const focused = useIsFocused();

  const [answering, setAnswering] = useState<Message>();
  const [editing, setEditing] = useState<{ message: Message; text: string }>();
  const [saving, setSaving] = useState(false);
  const [held, setHeld] = useState<{ message: Message; open: boolean }>();
  const [personId, setPersonId] = useState<string>();
  const [found, setFound] = useState<string>();
  const [away, setAway] = useState(false);
  const [adding, setAdding] = useState<"menu" | "library">();
  const [libraryIds, setLibraryIds] = useState<string[]>([]);
  const files = useFilesOf(key);
  const place = useMemo(
    () => ({ spaceId: chat.spaceId, conversationId: conversationOf(chat) }),
    [chat],
  );
  const picks = useFilePicks(key, MAX_CHAT_ATTACHMENTS - libraryIds.length, place);
  const colors = useNameColors(chat.spaceId);
  const library = useLibrary((state) => state.files);

  // Where the unread messages began when the chat opened. Reading them must not move the line.
  const [unreadThen] = useState(root ? 0 : chat.unread);
  const [newFrom, setNewFrom] = useState<string | null>();
  useEffect(() => {
    if (newFrom === undefined && history) {
      setNewFrom(
        (unreadThen && messages.filter((item) => item.authorId !== me).at(-unreadThen)?.id) || null,
      );
    }
  }, [history, messages, newFrom, unreadThen]);

  const load = useCallback(() => {
    const { loadMessages, loadReplies } = useChats.getState();
    return root ? loadReplies(root) : loadMessages(chat.id);
    // The thread stays the same one while what is known of its message changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chat.id, root?.id]);
  useEffect(() => void load(), [load]);
  useEffect(
    () =>
      void useChats
        .getState()
        .loadPins(chat.id)
        .catch(() => undefined),
    [chat.id],
  );

  const newest = messages.findLast((item) => !item.sending)?.seq;
  useEffect(() => {
    if (!newest || !focused || AppState.currentState !== "active") return;
    if (root) useChats.getState().readThread(root);
    else useChats.getState().read(chat.id);
  }, [chat.id, chat.unread, focused, newest, root]);
  useEffect(
    () =>
      focused
        ? showViewing({ spaceId: chat.spaceId, place: "channel", itemId: conversationOf(chat) })
        : undefined,
    [chat, focused],
  );

  const entries = useMemo(
    () => entriesOf(messages, newFrom ?? undefined, root),
    [messages, newFrom, root],
  );
  const latest = useRef(entries);
  useEffect(() => void (latest.current = entries), [entries]);

  const inside = useMemo(
    () => people.filter((person) => chat.memberIds.includes(person.id)),
    [chat.memberIds, people],
  );
  const record = useSpace(chat.spaceId);
  const roles = useMemo(
    () =>
      isDirect(chat)
        ? []
        : (record?.roles ?? []).filter((role) => role.mentionable && !role.is_default),
    [chat, record],
  );
  // Bots aren't in a chat, but whoever owns one can ask it there.
  const mine = useMemo(() => people.filter((person) => person.ownerId === me), [people]);
  const mentions = useMemo(() => mine.map((item) => item.name), [mine]);
  const myRoles = record?.members.find((member) => member.user_id === me)?.role_ids ?? noNames;
  const allowed = record?.conversations.find((item) => item.id === chat.id)?.permissions;
  const may = (permission: SpacePermission) => !allowed || allowed.includes(permission);

  const jump = useCallback(
    async (id: string) => {
      const show = () => {
        const index = latest.current.findIndex((entry) => entry.id === id);
        if (index < 0) return false;
        list.current?.scrollToIndex({ index, viewPosition: 0.5 });
        setFound(id);
        return true;
      };
      if (show()) return;
      const { find, reach } = useChats.getState();
      const message = await find(chat.spaceId, id).catch(() => undefined);
      // The rows are drawn a moment after they arrive.
      if (message && (await reach(key, message))) setTimeout(show, 120);
    },
    [chat.spaceId, key],
  );
  useEffect(() => {
    if (!found) return;
    const timer = setTimeout(() => setFound(undefined), 1600);
    return () => clearTimeout(timer);
  }, [found]);
  const opened = Boolean(history);
  useEffect(() => {
    if (!messageId || !opened) return;
    const timer = setTimeout(() => void jump(messageId), 350);
    return () => clearTimeout(timer);
  }, [jump, messageId, opened]);

  const answer = useCallback((message: Message) => {
    setEditing(undefined);
    setAnswering(message);
    input.current?.focus();
  }, []);
  const hold = useCallback((message: Message) => setHeld({ message, open: true }), []);
  const openThread = useCallback(
    (id: string) => navigation.navigate("Thread", { id, spaceId: chat.spaceId }),
    [chat.spaceId, navigation],
  );

  const submit = (written: string) => {
    const said = written.trim();
    if (editing) {
      if (!said || saving) return;
      setSaving(true);
      edit(editing.message, said)
        .then(() => setEditing(undefined))
        .catch(() => undefined)
        .finally(() => setSaving(false));
      return;
    }
    const linked = libraryIds.flatMap((id) => library.find((file) => file.id === id) ?? []);
    setSaving(true);
    tellTyping("");
    // The words stay in the box until the person has shown it is them.
    send(chat.id, said, {
      replyTo: answering?.id,
      threadOf: root?.id,
      attachments: files.flatMap((file) => file.space?.attachment ?? []),
      library: linked.map((file) => ({
        id: file.id,
        name: file.name,
        size: latestVersion(file).size,
        current_version: latestVersion(file).version,
      })),
      onStart: () => {
        setDraft(key, "");
        useDraftFiles.getState().put(key, []);
        setLibraryIds([]);
        setAnswering(undefined);
        setNewFrom(null);
        setSaving(false);
        list.current?.scrollToOffset({ offset: 0 });
      },
    })
      .catch(() => undefined)
      .finally(() => setSaving(false));
  };

  const openFile = useCallback(
    ({ spaceId }: Message, { id, name: called, size }: MessageFile) =>
      navigation.navigate("Attachment", { id, spaceId, name: called, size }),
    [navigation],
  );
  const openLibrary = useCallback(
    (id: string) => navigation.navigate("File", { id }),
    [navigation],
  );
  const toolsFor = (message: Message): MessageTool[] => {
    const mine = message.authorId === me;
    const pinned = Boolean(pins?.some((row) => row.id === message.id));
    if (message.bySystem) return [];
    return [
      {
        id: "reply",
        label: "Reply",
        icon: Reply,
        onSelect: () => afterSheet(() => answer(message)),
      },
      ...(mine
        ? [
            {
              id: "edit",
              label: "Edit",
              icon: Pencil,
              onSelect: () =>
                afterSheet(() => {
                  setAnswering(undefined);
                  setEditing({ message, text: message.text });
                  input.current?.focus();
                }),
            },
          ]
        : []),
      ...(root
        ? []
        : [
            {
              id: "thread",
              label: message.replies ? "Open thread" : "Create thread",
              icon: MessagesSquare,
              onSelect: () => openThread(message.id),
            },
          ]),
      ...(may("messages.pin")
        ? [
            {
              id: "pin",
              label: pinned ? "Unpin" : "Pin",
              icon: pinned ? PinOff : Pin,
              onSelect: () => void setPinned(message, !pinned),
            },
          ]
        : []),
      {
        id: "copy",
        label: "Copy",
        icon: Copy,
        onSelect: () => void Clipboard.setStringAsync(message.text),
      },
      // The message a thread hangs from is deleted in its channel, not from inside the thread.
      ...((mine || (allowed && may("messages.manage"))) && message.id !== root?.id
        ? [
            {
              id: "delete",
              label: "Delete",
              icon: Trash2,
              danger: true,
              onSelect: () => void remove(message),
            },
          ]
        : []),
    ];
  };

  const name = chatName(chat, people);
  const others = othersIn(chat, people);
  const activeId = editing?.message.id ?? answering?.id ?? found;

  return (
    <>
      <KeyboardPage
        foot={
          <ChatComposerFoot
            chat={chat}
            root={root}
            draftKey={key}
            name={name}
            people={people}
            inside={inside}
            mine={mine}
            roles={roles}
            inputRef={input}
            canWrite={may("messages.write")}
            canUpload={may("attachments.upload")}
            editing={editing}
            setEditing={setEditing}
            answering={answering}
            setAnswering={setAnswering}
            saving={saving}
            files={files}
            library={library}
            libraryIds={libraryIds}
            setLibraryIds={setLibraryIds}
            problem={problem}
            opened={opened}
            picksProblem={picks.problem}
            onDismissProblem={() => dismiss(key)}
            onOpenAdd={() => setAdding("menu")}
            onTellTyping={tellTyping}
            onSubmit={submit}
          />
        }
      >
        <View className="flex-1">
          {opened ? null : (
            <View className="absolute inset-0 z-10">
              <PaneLoading label="Opening the chat" problem={problem} onRetry={() => void load()} />
            </View>
          )}
          <FlatList
            ref={list}
            inverted
            data={entries}
            keyExtractor={(entry) => entry.id}
            initialNumToRender={24}
            maxToRenderPerBatch={12}
            windowSize={11}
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
            onEndReachedThreshold={1.5}
            onEndReached={() => void loadOlder(key)}
            ListFooterComponent={
              root ? undefined : history !== "complete" ? (
                <View className="h-14 items-center justify-center">
                  {history === "loading" ? <Spinner label="Loading older messages" /> : null}
                </View>
              ) : (
                <ChannelWelcome
                  mark={
                    isDirect(chat) ? (
                      others.length === 1 ? (
                        <Face person={others[0]!} size="xl" />
                      ) : (
                        <ChatFace chat={chat} people={people} />
                      )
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
              if (item.type === "replies")
                return (
                  <ChannelDivider
                    label={`${item.count} ${item.count === 1 ? "reply" : "replies"}`}
                  />
                );
              return (
                <MessageRow
                  message={item.message}
                  grouped={item.grouped}
                  active={item.id === activeId}
                  bots={mentions}
                  myRoles={myRoles}
                  inThread={Boolean(root)}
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
        onReact={
          may("messages.react") ? (emoji) => held && void react(held.message, emoji) : undefined
        }
        emojiPanel={(onPick) => <EmojiChoice onPick={onPick} />}
        tools={held ? toolsFor(held.message) : []}
      />
      <ActionSheet
        open={adding === "menu"}
        onClose={() => setAdding(undefined)}
        label="Add"
        rows={[
          ...picks.rows,
          {
            label: "Library file",
            icon: Library,
            onPress: () => afterSheet(() => setAdding("library")),
          },
        ]}
      />
      <LibraryPickSheet
        spaceId={chat.spaceId}
        open={adding === "library"}
        picked={libraryIds}
        most={MAX_CHAT_ATTACHMENTS - files.length}
        onClose={() => setAdding(undefined)}
        onPick={setLibraryIds}
      />
      {root ? null : (
        <FindInChat
          chatId={chat.id}
          open={finding}
          onClose={() => onFound?.()}
          onPick={(id) => void jump(id)}
        />
      )}
      <PersonSheet personId={personId} onClose={() => setPersonId(undefined)} />
    </>
  );
}
