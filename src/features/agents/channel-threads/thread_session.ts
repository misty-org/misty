import { invoke } from "@/native/invoke";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { threadAPI } from "./thread_api";
import { decodeBody } from "./thread_body";
import { threadPositions } from "./thread_moves";
import { useThreadStore } from "./thread_store";
import type { SessionBody, ThreadPlace } from "./thread_types";

const historyLimit = 40;
const historyChars = 60_000;

let deviceIdPromise: Promise<string | null> | null = null;

export function cachedDeviceId(): Promise<string | null> {
  if (!deviceIdPromise) {
    deviceIdPromise = thisComputerDeviceId()
      .then((id) => {
        if (!id) deviceIdPromise = null;
        return id;
      })
      .catch(() => {
        deviceIdPromise = null;
        return null;
      });
  }
  return deviceIdPromise;
}

export async function applySession(
  place: ThreadPlace,
  engine: string,
  row: Awaited<ReturnType<typeof threadAPI.session>>,
  device: string | null,
): Promise<number> {
  const account = agentAccountId();
  if (row.version > 0) {
    const body = decodeBody<SessionBody>(row.body);
    if (body && engine && body.engine === engine && device && body.deviceId === device) {
      const adopted = await invoke("engine_chat_adopt", {
        account,
        conversation: place.threadId,
        engine,
        sessionId: body.sessionId,
      })
        .then(() => true)
        .catch(() => false);
      if (adopted) return row.version;
    }
  }
  await invoke("engine_chat_clear", { account, conversation: place.threadId }).catch(
    () => undefined,
  );
  return row.version;
}

export async function saveSession(
  turn: { place: ThreadPlace; connectionId: string },
  version: number,
) {
  const { place } = turn;
  const [session, device] = await Promise.all([
    invoke<{ engine: string; sessionId: string } | null>("engine_chat_session", {
      account: agentAccountId(),
      conversation: place.threadId,
    }).catch(() => null),
    cachedDeviceId(),
  ]);
  if (!session?.sessionId || !device) return;
  const body: SessionBody = {
    v: 1,
    engine: session.engine,
    sessionId: session.sessionId,
    deviceId: device,
  };
  await threadAPI
    .putSession(place.spaceId, place.channelId, place.threadId, {
      body,
      version: version + 1,
      expected: version,
      connection_id: turn.connectionId,
    })
    .catch(() => undefined);
}

export function historyFor(
  place: ThreadPlace,
  personId: string,
  nameIn: (spaceId: string, userId: string) => string,
) {
  const entry = useThreadStore.getState().threads[place.threadId];
  if (!entry) return [];
  const { unsaid } = threadPositions(entry.messages);
  const rows = entry.messages.filter(
    (message) => message.row.id !== personId && !unsaid.has(message.row.id),
  );
  const senders = new Set(
    rows.filter((message) => message.row.kind === "person").map((m) => m.row.sender_user_id),
  );
  const named = senders.size > 1;
  const turns: { prompt: string; reply?: string; created_at: string }[] = [];
  for (let index = 0; index < rows.length; index += 1) {
    const message = rows[index]!;
    if (message.row.kind !== "person" || !message.text?.trim()) continue;
    const answer = rows
      .slice(index + 1)
      .find((next) => next.row.kind === "agent" && next.row.reply_to === message.row.id);
    turns.push({
      prompt: named
        ? `${nameIn(place.spaceId, message.row.sender_user_id)}: ${message.text}`
        : message.text,
      reply: answer?.turn?.message.content || undefined,
      created_at: message.row.created_at,
    });
  }
  const recent = turns.slice(-historyLimit);
  let size = 0;
  let start = recent.length;
  while (start > 0) {
    const turn = recent[start - 1]!;
    size += turn.prompt.length + (turn.reply?.length ?? 0);
    if (size > historyChars) break;
    start -= 1;
  }
  return recent.slice(start);
}
