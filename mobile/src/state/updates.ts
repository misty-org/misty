import { tellConnectionBack } from "@misty-ui/mobile";
import { botConversationTopic } from "@misty/agent-kit/bots/botConversations";
import { waitingTopic } from "@misty/agent-kit/bots/waiting";
import { permissionsTopic } from "@misty/live/permissions/permissionsApi";
import { coalescedReload, resetCoalescedReloads } from "@misty/live/realtime/coalescedReload";
import type { SpaceEvent } from "@misty/live/realtime/liveTypes";
import { runsTopic } from "@misty/agent-kit/runs/ownerRuns";
import { messageFromSpaceEvent, patchedBySpaceEvent } from "@misty/live/spaces/messageList";
import { sharedBuildChatTopic } from "@misty/live/spaces/sharedBuildChats";
import { sharedBuildChatHereTopic } from "@misty/live/spaces/sharedBuildWork";
import {
  sharedWorkspaceReactionTopic,
  sharedWorkspaceTopic,
  sharedWorkspaceTypingTopic,
  type SharedTurnReaction,
} from "@misty/live/spaces/sharedWorkspaces";
import { isReset, onAccountEvent, startAccountEvents, type AccountEvent } from "./accountEvents";
import { useAccount } from "./accountStore";
import { useBots } from "./botStore";
import { useCalendar } from "./calendarStore";
import {
  changedRows,
  currentUserId,
  lookUp,
  useChats,
  withNewMessage,
  withoutMessage,
} from "./chatStore";
import { defaultChatId } from "./chatTypes";
import { useDeviceTrust } from "./deviceTrustStore";
import { useLibrary } from "./libraryStore";
import {
  onLiveLost,
  onLiveMessage,
  onLiveOpen,
  onMissedEvents,
  onSpaceEvent,
  startLive,
} from "./live";
import { onScreen } from "./onScreen";
import { reloadPermissions } from "./permissionStore";
import {
  reloadSharedBuildChats,
  takeSharedBuildChatEvent,
  takeSharedBuildHereEvent,
} from "./sharedBuildChatsStore";
import { reloadShared, takeSharedEvent, useShared } from "./sharedStore";
import { useSpaces } from "./spaceStore";
import { useStore } from "./store";
import { useTasks } from "./taskStore";
import { useWorkspaceList } from "./workspaceStore";

const text = (value: unknown) => (typeof value === "string" ? value : "");

/** Reads something again. Asked many times at once, it is read once now and once after. */
const again = (key: string, run: () => Promise<unknown>) =>
  void coalescedReload(key, run).catch(() => undefined);

const waiting = new Map<string, ReturnType<typeof setTimeout>>();
/** For what a working agent changes every moment: at most once in each stretch of time. */
function soon(key: string, ms: number, run: () => Promise<unknown>) {
  if (waiting.has(key)) return;
  waiting.set(
    key,
    setTimeout(() => {
      waiting.delete(key);
      again(key, run);
    }, ms),
  );
}

const reloadSpaces = () => again("spaces", () => useSpaces.getState().load());
const reloadSpace = (id: string) =>
  useSpaces.getState().records?.[id]
    ? again(`space:${id}`, () => useSpaces.getState().reload(id))
    : reloadSpaces();
const reloadChannels = (id: string) =>
  useSpaces.getState().records?.[id]
    ? again(`channels:${id}`, () => useSpaces.getState().reload(id, "channels"))
    : reloadSpaces();
const reloadTasks = (spaceId: string) =>
  soon(`tasks:${spaceId}`, 400, () => useTasks.getState().load([spaceId]));
const reloadLibrary = (spaceId: string) =>
  soon(`library:${spaceId}`, 400, () => useLibrary.getState().load(spaceId));

/** What is open of the chats, read again. */
function reloadChats() {
  const { rows, pins, threads, loadMessages, loadReplies, loadPins, loadThreads, chats } =
    useChats.getState();
  const ids = new Set(chats.map((chat) => chat.id));
  for (const [key, list] of Object.entries(rows)) {
    if (ids.has(key)) again(`messages:${key}`, () => loadMessages(key));
    else {
      const spaceId = list[0]?.space_id;
      if (spaceId)
        again(`messages:${key}`, async () => {
          const root = await useChats.getState().find(spaceId, key);
          if (root) await loadReplies(root);
        });
    }
  }
  for (const id of Object.keys(pins)) again(`pins:${id}`, () => loadPins(id));
  for (const id of Object.keys(threads)) again(`threads:${id}`, () => loadThreads(id));
}

function takeMessage(event: SpaceEvent) {
  const { payload, space_id: spaceId } = event;
  const id = text(payload.message_id) || event.entity_id || text(payload.id);
  const chatId = text(payload.conversation_id) || defaultChatId(spaceId);
  if (event.type === "message.deleted") {
    useChats.setState((state) =>
      withoutMessage(state, id, text(payload.thread_root_id) || undefined),
    );
    return reloadChannels(spaceId);
  }
  if (event.type === "message.pinned" || event.type === "message.unpinned") {
    if (useChats.getState().pins[chatId])
      again(`pins:${chatId}`, () => useChats.getState().loadPins(chatId));
    return;
  }
  const row = messageFromSpaceEvent(event);
  if (event.type === "message.created") {
    if (row) useChats.setState((state) => withNewMessage(state, row));
    else if (useChats.getState().rows[chatId])
      again(`messages:${chatId}`, () => useChats.getState().loadMessages(chatId));
    if (row?.thread_root_id) {
      if (useChats.getState().threads[spaceId])
        again(`threads:${spaceId}`, () => useChats.getState().loadThreads(spaceId));
    } else reloadChannels(spaceId);
    return;
  }
  useChats.setState((state) =>
    lookUp(state, id)
      ? changedRows(
          state,
          id,
          (known) => patchedBySpaceEvent([known], event, currentUserId())?.[0] ?? row ?? known,
        )
      : {},
  );
}

function takeSpaceEvent(event: SpaceEvent) {
  const { type, payload, space_id: spaceId } = event;
  const kind = type.split(".")[0];
  switch (kind) {
    case "message":
      return takeMessage(event);
    case "read":
      if (!event.actor_user_id || event.actor_user_id === currentUserId())
        soon(`channels:${spaceId}`, 600, () => useSpaces.getState().reload(spaceId, "channels"));
      return;
    case "conversation":
    case "channel_category":
      return reloadChannels(spaceId);
    case "artifact":
      return reloadLibrary(spaceId);
    case "team":
    case "project":
    case "task":
    case "task_label":
    case "task_comment": {
      const taskId = text(payload.task_id) || (kind === "task" ? (event.entity_id ?? "") : "");
      if (useTasks.getState().details[taskId])
        soon(`task:${taskId}`, 250, () => useTasks.getState().read(taskId, spaceId));
      if (kind !== "task_comment") reloadTasks(spaceId);
      return;
    }
    case "agent":
      return reloadBots();
    case permissionsTopic:
      return soon(`permissions:${spaceId}`, 300, () => reloadPermissions(spaceId));
    case sharedWorkspaceTopic: {
      const workspaceId = text(payload.workspace_id) || event.entity_id || "";
      const chatId = text(payload.chat_id);
      if (type === sharedWorkspaceReactionTopic) {
        const turnId = text(payload.turn_id);
        if (turnId && Array.isArray(payload.reactions)) {
          const parsed: SharedTurnReaction[] = payload.reactions.flatMap((entry) => {
            if (!entry || typeof entry !== "object") return [];
            const record = entry as Record<string, unknown>;
            const emoji = text(record.emoji);
            if (!emoji) return [];
            const userIds = Array.isArray(record.user_ids)
              ? record.user_ids.filter(
                  (id): id is string => typeof id === "string" && id.length > 0,
                )
              : [];
            const count = typeof record.count === "number" ? record.count : userIds.length;
            return [{ emoji, count, user_ids: userIds }];
          });
          useShared.getState().applyReactionEvent(turnId, parsed);
        } else if (workspaceId) {
          soon(`shared reactions:${workspaceId}:${chatId}`, 300, () =>
            useShared.getState().loadReactions(spaceId, workspaceId, chatId || undefined),
          );
        }
        return;
      }
      if (type === sharedWorkspaceTypingTopic) {
        const userId = text(payload.user_id) || event.actor_user_id || "";
        if (workspaceId && userId) {
          useShared
            .getState()
            .applyTypingEvent(workspaceId, chatId, userId, payload.active === true);
        }
        return;
      }
      return takeSharedEvent(spaceId, { workspaceId, chatId, turnId: text(payload.turn_id) }, soon);
    }
    default:
      return useSpaces.getState().records?.[spaceId] && type !== "space.deleted"
        ? reloadSpace(spaceId)
        : reloadSpaces();
  }
}

/** How long someone is shown as writing after the last word of it. */
const TYPING_MS = 4000;
const typingEnds = new Map<string, ReturnType<typeof setTimeout>>();
function setTyping(chatId: string, userId: string, on: boolean) {
  const key = `${chatId} ${userId}`;
  clearTimeout(typingEnds.get(key));
  typingEnds.delete(key);
  if (on)
    typingEnds.set(
      key,
      setTimeout(() => setTyping(chatId, userId, false), TYPING_MS),
    );
  useChats.setState(({ typing }) => {
    const now = typing[chatId] ?? [];
    if (now.includes(userId) === on) return {};
    return {
      typing: { ...typing, [chatId]: on ? [...now, userId] : now.filter((id) => id !== userId) },
    };
  });
}

function takeMessageType(message: Record<string, unknown>) {
  const spaceId = text(message.space_id);
  const deviceId = text(message.device_id);
  switch (message.type) {
    case "typing": {
      const userId = text(message.user_id);
      if (userId && userId !== currentUserId())
        setTyping(
          text(message.conversation_id) || defaultChatId(spaceId),
          userId,
          message.active === true,
        );
      return;
    }
    case "control":
      if (message.action === "library.changed") return reloadLibrary(spaceId);
      if (message.action === "personal_agent.changed") return reloadBots();
      return reloadSpaces();
    case "status":
    case "host.presence":
      return reloadSharedPresence();
    case "device.presence": {
      const online = message.online === true;
      useStore.setState(({ computers }) => ({
        computers: computers.map((item) =>
          item.id === deviceId
            ? { ...item, online, lastSeen: online ? item.lastSeen : new Date().toISOString() }
            : item,
        ),
      }));
      // A computer that just woke may be a new one, or have other workspaces than before.
      if (online) reloadComputers();
      reloadSharedPresence();
      return;
    }
    case "device.main":
    case "device.removed":
      return reloadComputers();
  }
}

const reloadSharedPresence = () => {
  const spaceId = useChats.getState().spaceId;
  if (spaceId && useShared.getState().bySpace[spaceId]) {
    soon(`shared presence:${spaceId}`, 1500, () => useShared.getState().load(spaceId));
  }
};
const reloadComputers = () => {
  soon("computers", 300, () => useStore.getState().loadComputers());
  soon("workspaces", 300, () => useWorkspaceList.getState().load());
};
const reloadBots = () => {
  soon("bots", 300, () => useBots.getState().load());
  for (const id of onScreen("bot"))
    soon(`bot:${id}`, 300, () => useBots.getState().loadBotDetails(id));
  if (onScreen("bot_groups").length) soon("bot groups", 300, () => useBots.getState().loadGroups());
  for (const id of onScreen("bot_group"))
    soon(`bot group:${id}`, 300, () => useBots.getState().loadGroupMessages(id));
};
/** What waits for the person, and what a Bot or an agent asks. */
const reloadWaiting = () => {
  soon("waiting", 300, () => useBots.getState().loadWaiting());
  soon("bot questions", 300, () => useBots.getState().loadQuestions());
};
const reloadWork = () => again("work", () => useStore.getState().loadAll());

function takeConversation(id: string) {
  const known = useStore.getState().conversations.find((item) => item.id === id);
  if (known?.loaded) again(`conversation:${id}`, () => useStore.getState().load(id));
  // Titles, states and new conversations come with the list.
  soon("conversations", known ? 2500 : 300, () => useStore.getState().loadList());
}

/** Reads everything of the account again that this phone shows or keeps. */
function reloadAccount() {
  reloadWork();
  for (const id of onScreen("conversation"))
    again(`conversation:${id}`, () => useStore.getState().load(id));
  again("workspaces", () => useWorkspaceList.getState().load());
  reloadBots();
  again("devices", () => useDeviceTrust.getState().load());
  if (useCalendar.getState().loaded) again("calendar", () => useCalendar.getState().loadWeek());
  again("permissions", () => reloadPermissions());
  again("shared", reloadShared);
  again("shared-build-chats", reloadSharedBuildChats);
}

function takeAccountEvent(event: AccountEvent) {
  if (isReset(event)) return reloadAccount();
  const id = text(event.id);
  switch (event.topic) {
    case "conversation":
    case "queued_message":
      return id ? takeConversation(id) : reloadWork();
    case sharedBuildChatTopic:
      return takeSharedBuildChatEvent(id, soon);
    case sharedBuildChatHereTopic:
      return takeSharedBuildHereEvent(id, soon);
    case botConversationTopic:
      return soon("bot conversations", 300, () => useBots.getState().loadConversations());
    case waitingTopic:
    case "bot_question":
      return reloadWaiting();
    case runsTopic:
      return soon("runs", 300, () => useBots.getState().loadRuns());
    case permissionsTopic:
      return soon("permissions", 300, () => reloadPermissions());
    case "workspaces":
      return soon("workspaces", 300, () => useWorkspaceList.getState().load());
    case "calendar":
      return soon("calendar", 300, () => useCalendar.getState().loadWeek());
    case "owner_page":
      // The calendar keeps the pages its events hold. Only one it has needs to be read again.
      if (useCalendar.getState().pagesById[id])
        again(`page:${id}`, () => useCalendar.getState().loadPage(id));
      return;
    case "security.new_sign_in":
    case "security.session_revoked":
    case "security.second_factor_changed":
      again("account", () => useAccount.getState().check());
      return again("sessions", () => useAccount.getState().loadSessions());
  }
  if (event.topic.startsWith("bot")) return reloadBots();
  if (event.topic.startsWith("security."))
    return soon("devices", 300, () => useDeviceTrust.getState().load());
}

/** What couldn't be read while there was no connection, read again now that there is one. */
function reloadFailed() {
  if (useSpaces.getState().problem) reloadSpaces();
  if (useTasks.getState().problem) again("tasks", () => useTasks.getState().load());
  if (useStore.getState().problem) reloadWork();
  if (useWorkspaceList.getState().problem)
    again("workspaces", () => useWorkspaceList.getState().load());
  if (useBots.getState().problem) reloadBots();
  if (useDeviceTrust.getState().problem) again("devices", () => useDeviceTrust.getState().load());
  if (useCalendar.getState().problem) again("calendar", () => useCalendar.getState().loadWeek());
  tellConnectionBack();
}

/** Keeps everything on the phone as the server has it until the answer is called. */
export function startUpdates(): () => void {
  // Until this phone is confirmed it only follows the Spaces. Then this starts again, with everything.
  const { unconfirmed } = useAccount.getState();
  const spacesAndTasks = () => {
    again("spaces", async () => {
      await useSpaces.getState().load();
      await useTasks.getState().load();
    });
  };
  const stops = [
    onSpaceEvent(takeSpaceEvent),
    onMissedEvents(() => {
      spacesAndTasks();
      reloadChats();
      for (const spaceId of new Set(useLibrary.getState().files.map((file) => file.spaceId)))
        reloadLibrary(spaceId);
    }),
    onLiveMessage(takeMessageType),
    onLiveOpen(() => {
      reloadFailed();
      if (!unconfirmed) void useStore.getState().sendKept();
    }),
    onLiveLost(() => {
      useChats.setState({ typing: {} });
      useShared.setState({ typing: {} });
    }),
    onAccountEvent(takeAccountEvent),
  ];
  spacesAndTasks();
  stops.push(startLive());
  if (!unconfirmed) {
    reloadAccount();
    void useStore.getState().sendKept();
    stops.push(startAccountEvents());
  }
  return () => {
    for (const stop of stops) stop();
    for (const timer of [...waiting.values(), ...typingEnds.values()]) clearTimeout(timer);
    waiting.clear();
    typingEnds.clear();
    resetCoalescedReloads();
  };
}
