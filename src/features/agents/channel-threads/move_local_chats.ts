import { notify } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  onRealtimeConnection,
  realtimeConnectionId,
  spaceRequest,
  spacesAPI,
  SpaceRequestError,
  useSpacesStore,
} from "@/features/spaces";
import { spaceAgentsAPI } from "@/features/agents/api/space_agents";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import { localChats } from "@/features/agents/conversations/state/local_chats";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type {
  GlobalAiConversation,
  GlobalAiMessage,
} from "@/features/agents/conversations/state/conversation_types";
import {
  restoreEngineTurn,
  useEngineTurnStore,
} from "@/features/agents/conversations/view/engine/engine_turn_store";
import { threadAPI } from "./thread_api";
import { sealJSON, shrinkToFit } from "./thread_seal";
import { loadChannel, type ChannelPlace } from "./thread_store";
import type {
  AgentThreadRow,
  PersonBody,
  SessionBody,
  StoredTurnMessage,
  ThreadMetaBody,
  ThreadPlace,
  TurnBody,
} from "./thread_types";

interface Move {
  spaceId: string;
  channelId: string;
  projectId: string;
  agentId: string;
  threadId: string;
  stage: "made" | "done";
  sent: number;
  titled?: boolean;
}

interface Marker {
  moves: Record<string, Move>;
  reported: string[];
}

interface AgentHome {
  spaceId: string;
  projectId: string;
  agentId: string;
  name: string;
}

interface ImportItem {
  kind: "person" | "agent";
  client_nonce?: string;
  turn_nonce?: string;
  epoch: number;
  sealed: string;
  created_at: string;
}

type ImportedThread = AgentThreadRow & { imported?: boolean; importing?: boolean };

type SpaceConversation = Awaited<
  ReturnType<typeof spacesAPI.conversations>
>["conversations"][number];

type ChannelChoice = { channelId: string } | { refused: true } | { later: true };

const batchItems = 200;
const batchBytes = 12 * 1024 * 1024;
const personBudget = 60_000;
const turnBudget = 3_500_000;
const folderNonce = "import";
const earliest = Date.parse("2020-01-01T00:00:00Z");

const markerKey = (account: string) => `misty:local-chat-moves:v1:${account}`;

function readMarker(account: string): Marker {
  try {
    const stored = window.localStorage.getItem(markerKey(account));
    const parsed = stored ? (JSON.parse(stored) as Partial<Marker>) : {};
    return { moves: parsed.moves ?? {}, reported: parsed.reported ?? [] };
  } catch {
    return { moves: {}, reported: [] };
  }
}

function writeMarker(account: string, marker: Marker) {
  try {
    window.localStorage.setItem(markerKey(account), JSON.stringify(marker));
  } catch {}
}

const threadPath = (spaceId: string, channelId: string, threadId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(channelId)}/agent-threads${
    threadId ? `/${encodeURIComponent(threadId)}` : ""
  }`;

async function call<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const headers = new Headers(await readDeviceHeaders());
  return spaceRequest<T>(path, {
    method,
    headers,
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

const importAPI = {
  create: (spaceId: string, channelId: string) =>
    call<ImportedThread>(threadPath(spaceId, channelId, ""), "POST", {
      open: false,
      imported: true,
    }),
  items: (place: ThreadPlace, items: ImportItem[]) =>
    call<{ last_seq: number }>(
      `${threadPath(place.spaceId, place.channelId, place.threadId)}/import`,
      "POST",
      { items },
    ),
  lease: (place: ThreadPlace, connectionId: string) =>
    call<{ lease: boolean }>(
      `${threadPath(place.spaceId, place.channelId, place.threadId)}/import/lease`,
      "POST",
      { connection_id: connectionId },
    ),
  done: (place: ThreadPlace) =>
    call<ImportedThread>(
      `${threadPath(place.spaceId, place.channelId, place.threadId)}/import/done`,
      "POST",
    ),
  folder: (place: ThreadPlace) =>
    call<{ version: number }>(
      `${threadPath(place.spaceId, place.channelId, place.threadId)}/folder`,
    ),
};

const codeOf = (error: unknown) => (error instanceof SpaceRequestError ? error.code : undefined);
const statusOf = (error: unknown) => (error instanceof SpaceRequestError ? error.status : 0);

async function nonceFor(prefix: string, chatId: string, messageId: string) {
  const digest = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(`${chatId}\0${messageId}`),
  );
  const hex = [...new Uint8Array(digest)]
    .slice(0, 16)
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
  return `${prefix}_${hex}`;
}

function importTime(at: string) {
  const now = Date.now();
  const parsed = Date.parse(at);
  if (Number.isNaN(parsed)) return new Date(now).toISOString();
  return new Date(Math.min(Math.max(parsed, earliest), now)).toISOString();
}

const sealedBytes = (sealed: string) => Math.ceil((sealed.length * 3) / 4);

function storedMessage(message: GlobalAiMessage): StoredTurnMessage {
  const {
    id: _id,
    appRequest: _appRequest,
    screenRequest: _screenRequest,
    folderGrants: _folderGrants,
    artifact: _artifact,
    author: _author,
    runBy: _runBy,
    stoppedBy: _stoppedBy,
    activity: _activity,
    ...kept
  } = message;
  if (kept.state === "pending" || kept.state === "streaming")
    return {
      ...kept,
      state: "failed",
      retryable: false,
      content: kept.content || "This turn stopped before it finished.",
    };
  return kept;
}

async function turnBodyOf(message: GlobalAiMessage): Promise<TurnBody> {
  const invocationId = message.invocationId ?? "";
  if (invocationId) await restoreEngineTurn(invocationId).catch(() => undefined);
  const body: TurnBody = {
    v: 1,
    invocationId,
    message: storedMessage(message),
    engine: invocationId ? useEngineTurnStore.getState().byRun[invocationId] : undefined,
    liveSeq: 0,
    done: true,
  };
  return (
    shrinkToFit(body, turnBudget) ?? {
      ...body,
      message: { ...body.message, progress: [], content: body.message.content.slice(0, 200_000) },
      engine: undefined,
    }
  );
}

function personBodyOf(message: GlobalAiMessage): PersonBody {
  const body: PersonBody = { v: 1, text: message.content };
  return shrinkToFit(body, personBudget) ?? { v: 1, text: message.content.slice(0, 15_000) };
}

async function itemOf(
  place: ThreadPlace,
  chatId: string,
  message: GlobalAiMessage,
): Promise<ImportItem> {
  const created_at = importTime(message.createdAt);
  if (message.role === "user") {
    const nonce = await nonceFor("msg", chatId, message.id);
    const sealed = await sealJSON(place, { kind: "message", nonce }, personBodyOf(message));
    return { kind: "person", client_nonce: nonce, ...sealed, created_at };
  }
  const nonce = await nonceFor("turn", chatId, message.id);
  const sealed = await sealJSON(place, { kind: "turn", nonce }, await turnBodyOf(message));
  return { kind: "agent", turn_nonce: nonce, ...sealed, created_at };
}

async function wholeHistory(account: string, chat: GlobalAiConversation) {
  let messages = chat.messages;
  let before = chat.messageBeforeSeq;
  let more = chat.hasOlderMessages === true;
  while (more && before !== undefined) {
    const page = await localChats.messagesPage(account, chat.id, before);
    messages = [...page.messages, ...messages];
    if (page.beforeSeq === before) break;
    before = page.beforeSeq;
    more = page.hasOlder;
  }
  return messages;
}

async function freshHistory(account: string, chatId: string) {
  const page = await localChats.messagesPage(account, chatId);
  return wholeHistory(account, {
    id: chatId,
    title: "",
    createdAt: "",
    updatedAt: "",
    messages: page.messages,
    messageBeforeSeq: page.beforeSeq,
    hasOlderMessages: page.hasOlder,
    remote: false,
  });
}

function waitForConnection(ms: number): Promise<string> {
  const now = realtimeConnectionId();
  if (now) return Promise.resolve(now);
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      stop();
      reject(new Error("no_connection"));
    }, ms);
    const stop = onRealtimeConnection((id) => {
      if (!id) return;
      clearTimeout(timer);
      stop();
      resolve(id);
    });
  });
}

async function sealTitle(place: ThreadPlace, title: string) {
  const body: ThreadMetaBody = { v: 1, title };
  const sealed = await sealJSON(place, { kind: "meta" }, body);
  await threadAPI.update(place.spaceId, place.channelId, place.threadId, sealed);
}

async function pushSession(
  place: ThreadPlace,
  account: string,
  chatId: string,
  connectionId: string,
) {
  const current = await threadAPI.session(place.spaceId, place.channelId, place.threadId);
  if (current.version > 0) return;
  const read = (conversation: string) =>
    invoke<{ engine: string; sessionId: string } | null>("engine_chat_session", {
      account,
      conversation,
    }).catch(() => null);
  const session = (await read(place.threadId)) ?? (await read(chatId));
  const device = await thisComputerDeviceId().catch(() => null);
  if (!session?.sessionId || !device) return;
  const body: SessionBody = {
    v: 1,
    engine: session.engine,
    sessionId: session.sessionId,
    deviceId: device,
  };
  const sealed = await sealJSON(place, { kind: "session", version: 1 }, body);
  await threadAPI
    .putSession(place.spaceId, place.channelId, place.threadId, {
      ...sealed,
      version: 1,
      expected: 0,
      connection_id: connectionId,
    })
    .catch((error: unknown) => {
      if (codeOf(error) !== "version_conflict") throw error;
    });
}

async function hasFolder(place: ThreadPlace) {
  try {
    await importAPI.folder(place);
    return true;
  } catch (error) {
    if (statusOf(error) === 404) return false;
    throw error;
  }
}

async function uploadFolder(place: ThreadPlace, account: string, chatId: string) {
  if (await hasFolder(place)) return;
  const connectionId = await waitForConnection(20_000);
  try {
    await importAPI.lease(place, connectionId);
  } catch (error) {
    if (codeOf(error) === "folder_exists") return;
    throw error;
  }
  await pushSession(place, account, chatId, connectionId).catch(() => undefined);
  await invoke("thread_folder_push", {
    spaceId: place.spaceId,
    projectId: place.projectId,
    channelId: place.channelId,
    threadId: place.threadId,
    turnNonce: folderNonce,
    connectionId,
  });
}

async function sendHistory(
  place: ThreadPlace,
  account: string,
  chatId: string,
  move: Move,
  save: () => void,
  history: GlobalAiMessage[],
) {
  let messages = history;
  for (;;) {
    while (move.sent < messages.length) {
      const items: ImportItem[] = [];
      let bytes = 0;
      let at = move.sent;
      while (at < messages.length && items.length < batchItems) {
        const item = await itemOf(place, chatId, messages[at]!);
        const size = sealedBytes(item.sealed);
        if (items.length && bytes + size > batchBytes) break;
        items.push(item);
        bytes += size;
        at += 1;
      }
      await importAPI.items(place, items);
      move.sent = at;
      save();
    }
    const again = await freshHistory(account, chatId);
    if (again.length <= messages.length) return;
    messages = again;
  }
}

async function findThread(move: Move): Promise<ImportedThread | undefined> {
  const { threads } = await threadAPI.list(move.spaceId, move.channelId);
  return (threads as ImportedThread[]).find((thread) => thread.id === move.threadId);
}

const canSend = (channel: SpaceConversation) =>
  !channel.permissions ||
  channel.permissions.includes("messages.write") ||
  channel.permissions.includes("administrator");

async function channelFor(home: AgentHome): Promise<ChannelChoice> {
  let listed: Awaited<ReturnType<typeof spacesAPI.conversations>>;
  try {
    listed = await spacesAPI.conversations(home.spaceId);
  } catch {
    return { later: true };
  }
  const found = listed.conversations
    .filter(
      (channel) =>
        channel.kind === "agent" &&
        channel.agent_id === home.agentId &&
        channel.readable !== false &&
        canSend(channel),
    )
    .sort((a, b) => a.created_at.localeCompare(b.created_at))[0];
  if (found) return { channelId: found.id };
  const category = [...(listed.categories ?? [])].sort((a, b) => a.position - b.position)[0];
  try {
    const made = await spacesAPI.createConversation(
      home.spaceId,
      home.name.slice(0, 80) || "Agent",
      {
        kind: "agent",
        agentId: home.agentId,
        categoryId: category?.id ?? null,
      },
    );
    return { channelId: made.id };
  } catch (error) {
    const status = statusOf(error);
    return status >= 400 && status < 500 ? { refused: true } : { later: true };
  }
}

async function agentHomes(): Promise<Map<string, AgentHome>> {
  const homes = new Map<string, AgentHome>();
  for (const space of useSpacesStore.getState().spaces) {
    const listed = await spaceAgentsAPI.list(space.id).catch(() => null);
    for (const agent of listed?.agents ?? []) {
      if (!agent.project_id || homes.has(agent.agent_id)) continue;
      homes.set(agent.agent_id, {
        spaceId: space.id,
        projectId: agent.project_id,
        agentId: agent.agent_id,
        name: agent.agent_name,
      });
    }
  }
  return homes;
}

function mainChatOf(chats: GlobalAiConversation[], agentId: string) {
  const own = chats.filter((chat) => chat.agentId === agentId && !chat.place);
  return (
    own.find((chat) => chat.dm) ??
    own
      .filter((chat) => !chat.threadOf && !chat.archivedAt)
      .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))[0]
  );
}

const rank = (chat: GlobalAiConversation) => (chat.side ? 0 : chat.threadOf ? 1 : 2);

async function dropLocal(account: string, chatId: string) {
  const store = useMistyStore.getState();
  if (store.accountId === account && store.conversations.some((chat) => chat.id === chatId)) {
    await store.deleteConversation(chatId);
    return;
  }
  await localChats.deleteConversation(account, chatId);
  void invoke("agents_forget_workspace", { conversationId: chatId }).catch(() => undefined);
}

interface Pass {
  moved: number;
  unfinished: boolean;
  refused: AgentHome[];
}

async function moveChat(
  account: string,
  chat: GlobalAiConversation,
  home: AgentHome,
  marker: Marker,
  channels: Map<string, ChannelChoice>,
  title: string,
  pass: Pass,
): Promise<boolean> {
  const save = () => writeMarker(account, marker);
  let move: Move | undefined = marker.moves[chat.id];
  if (move) {
    const thread = await findThread(move).catch((error: unknown) => {
      if (statusOf(error) === 404) return undefined;
      throw error;
    });
    if (!thread) {
      delete marker.moves[chat.id];
      save();
      move = undefined;
    } else if (thread.importing === false && move.stage !== "done") {
      move.stage = "done";
      save();
    }
  }
  if (!move) {
    const history = await wholeHistory(account, chat);
    if (!history.length) return false;
    let choice = channels.get(home.agentId);
    if (!choice) {
      choice = await channelFor(home);
      channels.set(home.agentId, choice);
    }
    if ("refused" in choice) {
      if (
        !marker.reported.includes(home.agentId) &&
        !pass.refused.some((agent) => agent.agentId === home.agentId)
      )
        pass.refused.push(home);
      return false;
    }
    if ("later" in choice) {
      pass.unfinished = true;
      return false;
    }
    const thread = await importAPI.create(home.spaceId, choice.channelId);
    move = {
      spaceId: home.spaceId,
      channelId: choice.channelId,
      projectId: home.projectId,
      agentId: home.agentId,
      threadId: thread.id,
      stage: "made",
      sent: 0,
    };
    marker.moves[chat.id] = move;
    save();
  }
  const current = move;
  const place: ThreadPlace = {
    spaceId: move.spaceId,
    channelId: move.channelId,
    projectId: move.projectId,
    agentId: move.agentId,
    threadId: move.threadId,
  };
  const nameThread = () =>
    current.titled
      ? Promise.resolve()
      : sealTitle(place, title)
          .then(() => {
            current.titled = true;
            save();
          })
          .catch(() => undefined);
  await nameThread();
  if (current.stage !== "done") {
    const history = await wholeHistory(account, chat);
    await invoke("thread_folder", {
      account,
      conversation: chat.id,
      thread: current.threadId,
      turn: history.filter((message) => message.role === "assistant" && message.invocationId)
        .length,
    });
    await sendHistory(place, account, chat.id, current, save, history);
    await uploadFolder(place, account, chat.id);
    await importAPI.done(place);
    current.stage = "done";
    save();
    await nameThread();
  }
  return true;
}

async function runPass(account: string): Promise<Pass> {
  const pass: Pass = { moved: 0, unfinished: false, refused: [] };
  const marker = readMarker(account);
  const chats = (await localChats.conversations(account)).filter(
    (chat) => chat.agentId && !chat.place,
  );
  const present = new Set(chats.map((chat) => chat.id));
  let changed = false;
  for (const id of Object.keys(marker.moves))
    if (!present.has(id)) {
      delete marker.moves[id];
      changed = true;
    }
  if (changed) writeMarker(account, marker);
  if (!chats.length) return pass;
  const homes = await agentHomes();
  const channels = new Map<string, ChannelChoice>();
  const ordered = [...chats].sort((a, b) => rank(a) - rank(b));
  const ready = new Set<string>();
  const touched = new Map<string, ChannelPlace>();
  for (const chat of ordered) {
    const home = homes.get(chat.agentId!);
    if (!home) continue;
    const main = mainChatOf(chats, chat.agentId!)?.id === chat.id && !chat.threadOf;
    const title = main ? home.name : chat.title?.trim() || "New thread";
    try {
      if (await moveChat(account, chat, home, marker, channels, title, pass)) {
        ready.add(chat.id);
        const move = marker.moves[chat.id]!;
        touched.set(move.channelId, {
          spaceId: move.spaceId,
          channelId: move.channelId,
          projectId: move.projectId,
          agentId: move.agentId,
        });
      }
    } catch {
      pass.unfinished = true;
    }
  }
  const left = new Set(chats.map((chat) => chat.id));
  for (const chat of ordered) {
    if (!ready.has(chat.id)) continue;
    const holds = chats.some(
      (other) =>
        other.side && other.threadOf === chat.id && left.has(other.id) && other.id !== chat.id,
    );
    if (holds) {
      pass.unfinished = true;
      continue;
    }
    try {
      await dropLocal(account, chat.id);
      left.delete(chat.id);
      delete marker.moves[chat.id];
      writeMarker(account, marker);
      pass.moved += 1;
    } catch {
      pass.unfinished = true;
    }
  }
  if (pass.refused.length) {
    marker.reported.push(...pass.refused.map((agent) => agent.agentId));
    writeMarker(account, marker);
  }
  for (const place of touched.values()) void loadChannel(place);
  return pass;
}

const refusedLine = (agents: AgentHome[]) => {
  const names = agents.map((agent) => agent.name);
  const list =
    names.length === 1
      ? names[0]
      : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
  return `Misty couldn't make an agent channel for ${list}, so ${
    names.length === 1 ? "its chats stay" : "their chats stay"
  } on this computer.`;
};

let inFlight: Promise<void> | null = null;
const settled = new Set<string>();

export function moveLocalChats(): Promise<void> {
  if (inFlight) return inFlight;
  const account = agentAccountId();
  if (!account || !hasTauriInternals() || settled.has(account) || !realtimeConnectionId())
    return Promise.resolve();
  inFlight = runPass(account)
    .then((pass) => {
      if (agentAccountId() !== account) return;
      if (!pass.unfinished) settled.add(account);
      if (pass.refused.length) notify({ message: refusedLine(pass.refused) });
      if (pass.moved)
        notify({
          message:
            pass.moved === 1
              ? "Moved 1 agent chat to its agent channel."
              : `Moved ${pass.moved} agent chats to their agent channels.`,
        });
    })
    .catch(() => undefined)
    .finally(() => {
      inFlight = null;
    });
  return inFlight;
}
