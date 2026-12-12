import { notify } from "@misty/ui";
import { disk } from "@/features/files";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { realtimeConnectionId } from "@/api/realtime/realtime_extras";
import { spaceIds, spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import { removeAgent, saveAgent } from "@/features/agents/personal/save_agent";
import { threadAPI } from "@/features/agents/channel-threads/thread_api";
import { byteSize, shrinkToFit, threadTitle } from "@/features/agents/channel-threads/thread_body";
import {
  codeOf,
  importAPI,
  importTime,
  nonceFor,
  statusOf,
  waitForConnection,
  type ImportItem,
} from "@/features/agents/channel-threads/move_local_chats";
import type {
  PersonBody,
  SessionBody,
  ThreadPlace,
  TurnBody,
} from "@/features/agents/channel-threads/thread_types";
import {
  localChannelsAPI,
  type LocalAgentChannel,
  type LocalAgentMessage,
  type LocalAgentThread,
} from "./local_channels_api";

interface ThreadMove {
  threadId: string;
  sent: number;
  titled?: boolean;
  folder?: boolean;
  done?: boolean;
}

interface ChannelMove {
  spaceId: string;
  agentId?: string;
  channelId?: string;
  threads: Record<string, ThreadMove>;
}

interface Marker {
  channels: Record<string, ChannelMove>;
  reported: string[];
  noticed?: boolean;
}

interface Pass {
  moved: number;
  unfinished: boolean;
  refused: string[];
  tell: boolean;
}

class Refused extends Error {}

const batchItems = 200;
const batchBytes = 12 * 1024 * 1024;
const personBudget = 60_000;
const turnBudget = 3_500_000;

const markerKey = (account: string) => `misty:local-channel-moves:v1:${account}`;

function readMarker(account: string): Marker {
  try {
    const stored = window.localStorage.getItem(markerKey(account));
    const parsed = stored ? (JSON.parse(stored) as Partial<Marker>) : {};
    return {
      channels: parsed.channels ?? {},
      reported: parsed.reported ?? [],
      noticed: parsed.noticed === true,
    };
  } catch {
    return { channels: {}, reported: [] };
  }
}

function writeMarker(account: string, marker: Marker) {
  try {
    window.localStorage.setItem(markerKey(account), JSON.stringify(marker));
  } catch {}
}

export function localText(message: Pick<LocalAgentMessage, "contentJson">): string {
  try {
    const parsed = JSON.parse(message.contentJson) as { text?: unknown };
    return typeof parsed.text === "string" ? parsed.text : "";
  } catch {
    return message.contentJson;
  }
}

export function personBodyOf(text: string): PersonBody {
  return (
    shrinkToFit<PersonBody>({ v: 1, text }, personBudget) ?? { v: 1, text: text.slice(0, 15_000) }
  );
}

export function turnBodyOf(text: string, createdAt: string): TurnBody {
  const body: TurnBody = {
    v: 2,
    invocationId: "",
    message: { role: "assistant", mode: "ask", content: text, createdAt, state: "completed" },
    items: [],
    liveSeq: 0,
    done: true,
  };
  return (
    shrinkToFit(body, turnBudget) ?? {
      ...body,
      message: { ...body.message, content: text.slice(0, 200_000) },
    }
  );
}

export async function importItemOf(
  threadId: string,
  message: LocalAgentMessage,
): Promise<ImportItem> {
  const created_at = importTime(message.createdAt);
  const text = localText(message);
  if (message.kind === "agent")
    return {
      kind: "agent",
      turn_nonce: await nonceFor("turn", threadId, message.id),
      body: turnBodyOf(text, created_at),
      created_at,
    };
  return {
    kind: "person",
    client_nonce: await nonceFor("msg", threadId, message.id),
    body: personBodyOf(text),
    created_at,
  };
}

async function refusable<T>(work: Promise<T>): Promise<T> {
  try {
    return await work;
  } catch (error) {
    const status = statusOf(error);
    if (status === 400 || status === 403) throw new Refused();
    throw error;
  }
}

async function makeChannel(channel: LocalAgentChannel, move: ChannelMove, save: () => void) {
  if (!move.agentId) {
    const agent = await refusable(
      saveAgent(
        {
          name: channel.title.trim().slice(0, 80) || "Agent",
          role: "",
          description: "",
          instructions: "",
          icon: "",
          avatar: {},
          reasoning_effort: "",
          enabled: true,
          engine: channel.engineId || undefined,
          project_id: "",
        },
        undefined,
        { spaceId: channel.spaceId },
      ),
    );
    if (!agent.revision) {
      await removeAgent(agent.id).catch(() => undefined);
      throw new Error("The agent didn't reach its Space yet.");
    }
    move.agentId = agent.id;
    save();
  }
  if (move.channelId) return;
  const listed = await spacesGateway.get().conversations(channel.spaceId);
  const known = (listed.categories ?? []).some((category) => category.id === channel.categoryId);
  const made = await refusable(
    spacesGateway
      .get()
      .createConversation(channel.spaceId, channel.title.trim().slice(0, 80) || "Agent", {
        kind: "agent",
        audience: "single",
        agentId: move.agentId,
        categoryId: known ? channel.categoryId : null,
      }),
  ).catch(async (error: unknown) => {
    if (error instanceof Refused && move.agentId) {
      const removed = await removeAgent(move.agentId).then(
        () => true,
        () => false,
      );
      if (removed) {
        move.agentId = undefined;
        save();
      }
    }
    throw error;
  });
  move.channelId = made.id;
  save();
}

async function sendMessages(
  place: ThreadPlace,
  move: ThreadMove,
  messages: LocalAgentMessage[],
  save: () => void,
) {
  while (move.sent < messages.length) {
    const items: ImportItem[] = [];
    let bytes = 0;
    let at = move.sent;
    while (at < messages.length && items.length < batchItems) {
      const item = await importItemOf(place.threadId, messages[at]!);
      const size = byteSize(item);
      if (items.length && bytes + size > batchBytes) break;
      items.push(item);
      bytes += size;
      at += 1;
    }
    await importAPI.items(place, items);
    move.sent = at;
    save();
  }
}

async function pushSession(place: ThreadPlace, thread: LocalAgentThread) {
  if (!thread.engineSessionId) return;
  const device = await thisComputerDeviceId().catch(() => null);
  if (!device) return;
  const connectionId = await waitForConnection(20_000);
  await importAPI.lease(place, connectionId);
  const body: SessionBody = {
    v: 1,
    engine: thread.engineId,
    sessionId: thread.engineSessionId,
    deviceId: device,
  };
  await threadAPI
    .putSession(place.spaceId, place.channelId, place.threadId, {
      body,
      version: 1,
      expected: 0,
      connection_id: connectionId,
    })
    .catch((error: unknown) => {
      if (codeOf(error) !== "version_conflict") throw error;
    });
}

async function moveThread(
  channel: LocalAgentChannel,
  thread: LocalAgentThread,
  move: ChannelMove,
  save: () => void,
) {
  const state = move.threads[thread.id] ?? { threadId: "", sent: 0 };
  move.threads[thread.id] = state;
  if (state.done) return;
  const messages = await localChannelsAPI.messages(thread.id);
  if (!messages.length && !thread.engineSessionId) {
    state.done = true;
    save();
    return;
  }
  if (!state.threadId) {
    const made = await importAPI.create(channel.spaceId, move.channelId!);
    state.threadId = made.id;
    save();
  }
  const place: ThreadPlace = {
    spaceId: channel.spaceId,
    channelId: move.channelId!,
    projectId: "",
    agentId: move.agentId!,
    threadId: state.threadId,
  };
  if (!state.titled) {
    const title = thread.title.trim() || (thread.main ? channel.title : "New thread");
    await threadAPI
      .update(place.spaceId, place.channelId, place.threadId, { title: threadTitle(title) })
      .then(() => {
        state.titled = true;
        save();
      })
      .catch(() => undefined);
  }
  await sendMessages(place, state, messages, save);
  await pushSession(place, thread).catch(() => undefined);
  if (thread.workingDir && thread.folderExists && !state.folder) {
    await disk
      .giveFolder({ agentId: place.agentId, path: thread.workingDir })
      .catch(() => undefined);
    state.folder = true;
    save();
  }
  await importAPI.done(place);
  state.done = true;
  save();
}

async function channelGone(move: ChannelMove) {
  if (!move.channelId) return false;
  try {
    await threadAPI.list(move.spaceId, move.channelId);
    return false;
  } catch (error) {
    return statusOf(error) === 404;
  }
}

async function moveChannel(account: string, channel: LocalAgentChannel, marker: Marker) {
  const save = () => writeMarker(account, marker);
  const move = marker.channels[channel.id] ?? { spaceId: channel.spaceId, threads: {} };
  marker.channels[channel.id] = move;
  if (await channelGone(move)) {
    move.channelId = undefined;
    move.threads = {};
    save();
  }
  await makeChannel(channel, move, save);
  for (const thread of channel.threads) await moveThread(channel, thread, move, save);
}

async function runPass(account: string): Promise<Pass> {
  const pass: Pass = { moved: 0, unfinished: false, refused: [], tell: false };
  const marker = readMarker(account);
  const mine = new Set(spaceIds());
  const spaces = (await localChannelsAPI.spaces()).filter((id) => mine.has(id));
  for (const spaceId of spaces) {
    const channels = await localChannelsAPI.list(spaceId, account).catch(() => null);
    if (!channels) {
      pass.unfinished = true;
      continue;
    }
    for (const channel of channels) {
      try {
        await moveChannel(account, channel, marker);
        await localChannelsAPI.forget(channel.id);
        delete marker.channels[channel.id];
        writeMarker(account, marker);
        pass.moved += 1;
      } catch (error) {
        if (error instanceof Refused) {
          if (!marker.reported.includes(channel.id)) {
            pass.refused.push(channel.title);
            marker.reported.push(channel.id);
            writeMarker(account, marker);
          }
        } else pass.unfinished = true;
      }
    }
  }
  if (pass.unfinished && !marker.noticed) {
    marker.noticed = true;
    pass.tell = true;
    writeMarker(account, marker);
  }
  return pass;
}

function oneAtATime<T>(work: () => Promise<T>): Promise<T> {
  const locks = typeof navigator === "undefined" ? undefined : navigator.locks;
  if (!locks) return work();
  return locks.request("misty:local-channel-moves", work) as Promise<T>;
}

let inFlight: Promise<void> | null = null;
const settled = new Set<string>();

export function moveLocalChannels(): Promise<void> {
  if (inFlight) return inFlight;
  const account = agentAccountId();
  if (!account || !hasTauriInternals() || settled.has(account) || !realtimeConnectionId())
    return Promise.resolve();
  inFlight = oneAtATime(() => runPass(account))
    .then((pass) => {
      if (agentAccountId() !== account) return;
      if (!pass.unfinished) settled.add(account);
      if (pass.refused.length)
        notify({
          message: `Misty couldn't make a single agent channel for ${pass.refused.join(", ")}, so it stays on this computer.`,
        });
      if (pass.tell)
        notify({
          message:
            "Some agent channels on this computer couldn't move to their Space yet. Misty tries again each time it opens.",
          tone: "error",
        });
      if (pass.moved)
        notify({
          message:
            pass.moved === 1
              ? "Moved 1 agent channel from this computer into its Space."
              : `Moved ${pass.moved} agent channels from this computer into their Spaces.`,
        });
    })
    .catch(() => undefined)
    .finally(() => {
      inFlight = null;
    });
  return inFlight;
}
