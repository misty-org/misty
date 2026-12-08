import { getCurrentWindow } from "@tauri-apps/api/window";
import { notify } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useUserStore } from "@/features/account/core";
import {
  realtimeConnectionId,
  sendRealtimeMessage,
  SpaceRequestError,
  threadFolderPull,
  threadFolderPush,
  threadFolderRestore,
  threadFolderVersions,
  type ThreadFolderStayed,
  type ThreadFolderTarget,
  useSpacesStore,
} from "@/features/spaces";
import {
  runtimeAiAPI as aiSurfaceAPI,
  subscribeAgentsInvocation as subscribeToAiInvocation,
} from "@/features/agents/agents_runtime";
import { admitLocalTurn } from "@/features/agents/local_run";
import { turnModes } from "@/features/agents/plans/agent_collaboration";
import { chatDeviceGrants } from "@/features/agents/personal/device_grants";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { listPersonalAgents } from "@/features/agents/personal/personal_agents_api";
import { fromSpace } from "@/features/agents/personal/agent_definition";
import { spaceAgentsAPI } from "@/features/agents/api/space_agents";
import { computerKit, kitOf, missingKit, missingKitLine } from "@/features/agents/kit/agent_kit";
import { useEngineTurnStore } from "@/features/agents/conversations/view/engine/engine_turn_store";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import type { AgentProfile } from "@/shared/schemas";
import { folderSynced } from "@/features/agents/context-panel/folder_synced";
import { setTurnsMoving } from "@/features/agents/conversations/view/thread_rewind";
import { threadAPI } from "./thread_api";
import { byteSize, newNonce, openJSON, sealJSON, shrinkToFit } from "./thread_seal";
import {
  addPending,
  dropLive,
  refreshQueue,
  rememberRow,
  setLive,
  settlePending,
  useThreadStore,
} from "./thread_store";
import { blankTurnMessage, endingEvents, reduceTurnMessage, sharedEvent } from "./turn_reducer";
import { threadPositions, turnsBetween } from "./thread_moves";
import { noteRanThread } from "@/features/agents/threads/last_ran_thread";
import type {
  AgentQueueEntryRow,
  AgentSent,
  LiveBody,
  OpenedQueueEntry,
  PersonBody,
  SessionBody,
  StoredTurnMessage,
  ThreadPlace,
  TurnBody,
} from "./thread_types";

const liveEvery = 120;
const storeEvery = 2_000;
const liveBudget = 9_000;
const turnBudget = 3_500_000;
const historyLimit = 40;
const historyChars = 60_000;

interface RunningTurn {
  place: ThreadPlace;
  agentId: string;
  nonce: string;
  connectionId: string;
  replyTo: string;
  invocationId?: string;
  storedId?: string;
  storing?: Promise<void>;
  stopRequested: boolean;
  liveSeq: number;
  waiting: AiInvocationEvent[];
  liveTimer?: ReturnType<typeof setTimeout>;
  storeTimer?: ReturnType<typeof setTimeout>;
  sending: Promise<void>;
  unsubscribe?: () => void;
  finished: boolean;
  pulled: boolean;
}

const running = new Map<string, RunningTurn>();

export const myId = () => {
  const user = useUserStore.getState();
  return user.me?.id || user.accountId || "";
};

export function nameIn(spaceId: string, userId: string | null | undefined): string {
  if (!userId) return "Someone";
  if (userId === myId()) return useUserStore.getState().me?.username || "You";
  return (
    useSpacesStore.getState().membersBySpace[spaceId]?.find((member) => member.user_id === userId)
      ?.name || "Someone"
  );
}

export const runsHere = (threadId: string) => running.has(threadId);

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

const waitLine = "Wait for the turn to end.";
const failureMarker = "I couldn't fully complete that request.";

const folderOf = (place: ThreadPlace): ThreadFolderTarget => ({
  spaceId: place.spaceId,
  projectId: place.projectId,
  channelId: place.channelId,
  threadId: place.threadId,
});

function stayedList(stayed: readonly ThreadFolderStayed[]): string {
  const names = stayed.map((item) => item.path);
  if (names.length <= 3) return names.join(", ");
  return `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`;
}

function noteTurn(turn: RunningTurn, note: string) {
  updateLive(turn, (message) => ({ ...message, notes: [...(message.notes ?? []), note] }));
}

async function agentFor(spaceId: string, agentId: string) {
  const mine = await listPersonalAgents(agentAccountId()).catch(() => [] as AgentProfile[]);
  const local = mine.find((item) => item.id === agentId);
  if (local) return { agent: local, stored: true };
  const listed = await spaceAgentsAPI.list(spaceId).catch(() => ({ agents: [] }));
  const found = listed.agents.find((item) => item.agent_id === agentId);
  return found ? { agent: fromSpace(found), stored: false } : null;
}

function liveMessage(turn: RunningTurn): GlobalAiMessage | undefined {
  return useThreadStore.getState().threads[turn.place.threadId]?.live[turn.nonce]?.message;
}

function updateLive(turn: RunningTurn, change: (message: GlobalAiMessage) => GlobalAiMessage) {
  const live = useThreadStore.getState().threads[turn.place.threadId]?.live[turn.nonce];
  if (!live) return;
  setLive(turn.place.threadId, { ...live, message: change(live.message) });
}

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
    ...kept
  } = message;
  return kept;
}

function turnBody(turn: RunningTurn, done: boolean): TurnBody {
  const message = liveMessage(turn) ?? blankTurnMessage(turn.nonce, new Date().toISOString());
  const body: TurnBody = {
    v: 1,
    invocationId: turn.invocationId ?? "",
    message: storedMessage(message),
    engine: turn.invocationId ? useEngineTurnStore.getState().byRun[turn.invocationId] : undefined,
    liveSeq: turn.liveSeq,
    done,
  };
  return (
    shrinkToFit(body, turnBudget) ?? {
      ...body,
      message: { ...body.message, progress: [], content: body.message.content.slice(0, 200_000) },
      engine: undefined,
    }
  );
}

function sendLive(turn: RunningTurn) {
  if (turn.liveTimer) clearTimeout(turn.liveTimer);
  turn.liveTimer = undefined;
  const events = turn.waiting;
  turn.waiting = [];
  if (!events.length || !turn.invocationId) return;
  const invocationId = turn.invocationId;
  const createdAt = liveMessage(turn)?.createdAt ?? new Date().toISOString();
  const batches: AiInvocationEvent[][] = [];
  let batch: AiInvocationEvent[] = [];
  for (const event of events) {
    const fitted = shrinkToFit(event, liveBudget - 400);
    if (!fitted) continue;
    if (batch.length && byteSize([...batch, fitted]) > liveBudget - 400) {
      batches.push(batch);
      batch = [];
    }
    batch.push(fitted);
  }
  if (batch.length) batches.push(batch);
  for (const part of batches) {
    turn.liveSeq += 1;
    const body: LiveBody = { v: 1, seq: turn.liveSeq, invocationId, createdAt, events: part };
    turn.sending = turn.sending
      .then(async () => {
        const sealed = await sealJSON(turn.place, { kind: "live", nonce: turn.nonce }, body);
        sendRealtimeMessage({
          type: "agent_turn_event",
          thread_id: turn.place.threadId,
          turn_nonce: turn.nonce,
          epoch: sealed.epoch,
          sealed: sealed.sealed,
        });
      })
      .catch(() => undefined);
  }
}

async function storeTurn(turn: RunningTurn, done: boolean): Promise<void> {
  const previous = turn.storing ?? Promise.resolve();
  const next = previous
    .catch(() => undefined)
    .then(async () => {
      const { place } = turn;
      const sealed = await sealJSON(
        place,
        { kind: "turn", nonce: turn.nonce },
        turnBody(turn, done),
      );
      const answer = turn.storedId
        ? await threadAPI.patchTurn(place.spaceId, place.channelId, place.threadId, turn.storedId, {
            ...sealed,
            turn_nonce: turn.nonce,
            connection_id: turn.connectionId,
            done,
          })
        : await threadAPI.postTurn(place.spaceId, place.channelId, place.threadId, {
            ...sealed,
            turn_nonce: turn.nonce,
            connection_id: turn.connectionId,
            reply_to: turn.replyTo || undefined,
            done,
          });
      turn.storedId = answer.message.id;
      if (done) await rememberRow(place, answer.message);
    });
  turn.storing = next;
  return next;
}

function scheduleStore(turn: RunningTurn) {
  if (turn.storeTimer || turn.finished) return;
  turn.storeTimer = setTimeout(() => {
    turn.storeTimer = undefined;
    if (turn.finished) return;
    sendLive(turn);
    void storeTurn(turn, false).catch((error: unknown) => lostRun(turn, error));
  }, storeEvery);
}

function lostRun(turn: RunningTurn, error: unknown) {
  if (!(error instanceof SpaceRequestError) || error.code !== "not_runner") return;
  if (turn.finished) return;
  turn.finished = true;
  if (turn.invocationId)
    void aiSurfaceAPI.cancelInvocation(turn.invocationId).catch(() => undefined);
  turn.unsubscribe?.();
  running.delete(turn.place.threadId);
  dropLive(turn.place.threadId, turn.nonce);
  notify({ message: "This computer lost the thread's run, so the turn stopped.", tone: "error" });
}

async function prepareSession(place: ThreadPlace, engine: string): Promise<number> {
  const account = agentAccountId();
  const row = await threadAPI.session(place.spaceId, place.channelId, place.threadId);
  const device = await thisComputerDeviceId().catch(() => null);
  if (row.version > 0 && row.sealed) {
    const body = await openJSON<SessionBody>(
      place,
      { kind: "session", version: row.version },
      row.sealed,
    ).catch(() => null);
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

async function saveSession(turn: RunningTurn, version: number) {
  const { place } = turn;
  const session = await invoke<{ engine: string; sessionId: string } | null>(
    "engine_chat_session",
    { account: agentAccountId(), conversation: place.threadId },
  ).catch(() => null);
  const device = await thisComputerDeviceId().catch(() => null);
  if (!session?.sessionId || !device) return;
  const body: SessionBody = {
    v: 1,
    engine: session.engine,
    sessionId: session.sessionId,
    deviceId: device,
  };
  const sealed = await sealJSON(place, { kind: "session", version: version + 1 }, body);
  await threadAPI
    .putSession(place.spaceId, place.channelId, place.threadId, {
      ...sealed,
      version: version + 1,
      expected: version,
      connection_id: turn.connectionId,
    })
    .catch(() => undefined);
}

function historyFor(place: ThreadPlace, personId: string) {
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

async function pushFolder(turn: RunningTurn) {
  try {
    const pushed = await threadFolderPush(folderOf(turn.place), turn.nonce, turn.connectionId);
    if (pushed.stayed_local.length)
      noteTurn(
        turn,
        `These files stayed on the computer that ran this turn: ${stayedList(pushed.stayed_local)}.`,
      );
  } catch (error) {
    updateLive(turn, (message) => ({
      ...message,
      content:
        `${message.content.trim()}\n\n${failureMarker} The thread's folder couldn't be saved: ${errorText(error)}`.trim(),
      state: "failed",
      retryable: true,
      activity: undefined,
    }));
  }
}

async function finish(turn: RunningTurn, sessionVersion: number | null) {
  if (turn.finished) return;
  turn.finished = true;
  if (turn.storeTimer) clearTimeout(turn.storeTimer);
  sendLive(turn);
  turn.unsubscribe?.();
  const { place } = turn;
  try {
    if (turn.pulled) await pushFolder(turn);
    if (sessionVersion !== null) await saveSession(turn, sessionVersion).catch(() => undefined);
    await storeTurn(turn, true);
  } catch (error) {
    notify({
      message: `The turn couldn't be saved to the thread: ${errorText(error)}`,
      tone: "error",
    });
    await threadAPI
      .release(place.spaceId, place.channelId, place.threadId, turn.connectionId)
      .catch(() => undefined);
  } finally {
    running.delete(place.threadId);
    dropLive(place.threadId, turn.nonce);
  }
}

async function runTurn(
  place: ThreadPlace,
  agentId: string,
  person: { id: string; text: string; senderUserId: string },
  connectionId: string,
) {
  const nonce = newNonce("turn");
  const turn: RunningTurn = {
    place,
    agentId,
    nonce,
    connectionId,
    replyTo: person.id,
    stopRequested: false,
    liveSeq: 0,
    waiting: [],
    sending: Promise.resolve(),
    finished: false,
    pulled: false,
  };
  running.set(place.threadId, turn);
  noteRanThread(agentAccountId(), place);
  setLive(place.threadId, {
    nonce,
    invocationId: "",
    userId: myId(),
    mine: true,
    message: blankTurnMessage(nonce, new Date().toISOString()),
    seq: 0,
    batches: [],
    replyTo: person.id,
  });
  let sessionVersion: number | null = null;
  const fail = async (message: string) => {
    updateLive(turn, (current) => ({
      ...current,
      content: message,
      state: "failed",
      retryable: true,
      activity: undefined,
    }));
    await finish(turn, null);
  };
  try {
    const found = await agentFor(place.spaceId, agentId);
    if (!found?.agent.enabled) return fail("This agent isn't in the Space any more.");
    const { agent, stored } = found;
    const here = await computerKit();
    const missing = missingKit(kitOf(agent), agent.engine ?? "", here);
    if (missing.length)
      return fail(`${agent.name} isn't ready on this computer. ${missingKitLine(missing, here)}.`);
    let elsewhere = "";
    try {
      const pulled = await threadFolderPull(folderOf(place));
      turn.pulled = true;
      elsewhere = stayedList(pulled.stayed_elsewhere);
    } catch (error) {
      return fail(`The thread's folder couldn't be brought to this computer: ${errorText(error)}`);
    } finally {
      folderSynced(place.threadId);
    }
    if (elsewhere)
      noteTurn(turn, `These files stayed on the computer that made them: ${elsewhere}.`);
    sessionVersion = await prepareSession(place, agent.engine ?? "");
    const starts = !useThreadStore
      .getState()
      .threads[place.threadId]?.messages.some((message) => message.row.kind === "agent");
    const modes = turnModes(place.threadId, starts);
    await admitLocalTurn(agentAccountId(), place.threadId, {
      mode: modes.collaborationMode,
      permissionMode: modes.permissionMode,
    }).catch(() => undefined);
    const asked =
      person.senderUserId && person.senderUserId !== myId()
        ? `${nameIn(place.spaceId, person.senderUserId)} asked:\n${person.text}`
        : person.text;
    const prompt = elsewhere
      ? `${asked}\n\nThese files stayed on the computer that made them: ${elsewhere}.`
      : asked;
    const created = await aiSurfaceAPI.createInvocation({
      agentId: agent.id,
      agentDefinition: stored ? undefined : agent,
      spaceId: place.spaceId,
      executionMode: "user",
      windowLabel: hasTauriInternals() ? getCurrentWindow().label : undefined,
      mode: "drawer",
      surfaceId: "global",
      trigger: "message",
      prompt,
      historyTurns: historyFor(place, person.id),
      originDeviceId: (await thisComputerDeviceId().catch(() => null)) ?? undefined,
      context: [],
      deviceContexts: await chatDeviceGrants(place.threadId, false).catch(() => []),
      collaborationMode: modes.collaborationMode,
      permissionMode: modes.permissionMode,
      conversationId: place.threadId,
      idempotencyKey: `thread-turn:${nonce}`,
    });
    turn.invocationId = created.invocationId;
    updateLive(turn, (message) => ({ ...message, invocationId: created.invocationId }));
    const live = useThreadStore.getState().threads[place.threadId]?.live[nonce];
    if (live) setLive(place.threadId, { ...live, invocationId: created.invocationId });
    if (turn.stopRequested) void aiSurfaceAPI.cancelInvocation(created.invocationId);
    void storeTurn(turn, false).catch((error: unknown) => lostRun(turn, error));
    const version = sessionVersion;
    turn.unsubscribe = subscribeToAiInvocation(created.eventsUrl, {
      onEvent: (event) => {
        if (turn.finished || !sharedEvent(event)) return;
        updateLive(turn, (message) => reduceTurnMessage(message, event));
        turn.waiting.push(event);
        if (!turn.liveTimer) turn.liveTimer = setTimeout(() => sendLive(turn), liveEvery);
        scheduleStore(turn);
        if (endingEvents.has(event.type)) void finish(turn, version);
      },
      onError: (error) => {
        if (turn.finished) return;
        updateLive(turn, (message) => ({
          ...message,
          content: message.content || error.message,
          state: "failed",
          retryable: true,
          activity: undefined,
        }));
        void finish(turn, version);
      },
    });
  } catch (error) {
    await fail(`The turn couldn't start: ${errorText(error)}`);
  }
}

function connectionOrThrow(): string {
  const connectionId = realtimeConnectionId();
  if (!connectionId)
    throw new Error("Misty isn't connected to the Space right now. Try again in a moment.");
  return connectionId;
}

function afterSent(
  place: ThreadPlace,
  agentId: string,
  sent: AgentSent,
  connectionId: string,
  person: { text: string; senderUserId: string },
) {
  if (sent.message) void rememberRow(place, sent.message);
  if (sent.queued) void refreshQueue(place).catch(() => undefined);
  if (sent.lease && sent.message)
    void runTurn(
      place,
      agentId,
      { id: sent.message.id, text: person.text, senderUserId: person.senderUserId },
      connectionId,
    );
}

export async function sendThreadMessage(place: ThreadPlace, agentId: string, text: string) {
  const nonce = newNonce("msg");
  addPending(place.threadId, { nonce, text, createdAt: new Date().toISOString() });
  try {
    const connectionId = connectionOrThrow();
    const body: PersonBody = { v: 1, text };
    const sealed = await sealJSON(place, { kind: "message", nonce }, body);
    const sent = await threadAPI.send(place.spaceId, place.channelId, place.threadId, {
      ...sealed,
      client_nonce: nonce,
      connection_id: connectionId,
    });
    if (!sent.message) settlePending(place.threadId, nonce);
    afterSent(place, agentId, sent, connectionId, { text, senderUserId: myId() });
  } catch (error) {
    settlePending(place.threadId, nonce, errorText(error));
    throw error;
  }
}

export async function claimQueued(
  place: ThreadPlace,
  agentId: string,
  entry: Pick<AgentQueueEntryRow, "id" | "client_nonce" | "sender_user_id">,
  text: string,
) {
  const connectionId = connectionOrThrow();
  const body: PersonBody = { v: 1, text };
  const sealed = await sealJSON(place, { kind: "message", nonce: entry.client_nonce }, body);
  const sent = await threadAPI.claim(place.spaceId, place.channelId, place.threadId, entry.id, {
    ...sealed,
    connection_id: connectionId,
  });
  afterSent(place, agentId, sent, connectionId, { text, senderUserId: entry.sender_user_id });
}

export async function claimOwnNext(place: ThreadPlace, agentId: string, entryId: string) {
  if (running.has(place.threadId)) return;
  await refreshQueue(place).catch(() => undefined);
  const entry = useThreadStore
    .getState()
    .threads[place.threadId]?.queue.find((item) => item.row.id === entryId);
  if (!entry || entry.failed || entry.row.sender_user_id !== myId()) return;
  if (!entry.text.trim()) {
    await withdrawQueued(place, entry).catch(() => undefined);
    return;
  }
  await claimQueued(place, agentId, entry.row, entry.text).catch((error: unknown) => {
    if (error instanceof SpaceRequestError && error.status === 409) return;
    notify({ message: `Your queued message couldn't start: ${errorText(error)}`, tone: "error" });
  });
}

export async function editQueued(place: ThreadPlace, entry: OpenedQueueEntry, text: string) {
  const body: PersonBody = { v: 1, text };
  const sealed = await sealJSON(place, { kind: "queue", nonce: entry.row.client_nonce }, body);
  await threadAPI.editQueued(place.spaceId, place.channelId, place.threadId, entry.row.id, sealed);
  await refreshQueue(place);
}

export async function withdrawQueued(place: ThreadPlace, entry: OpenedQueueEntry) {
  await threadAPI.withdrawQueued(place.spaceId, place.channelId, place.threadId, entry.row.id);
  await refreshQueue(place);
}

export function stopThreadTurn(place: ThreadPlace) {
  const turn = running.get(place.threadId);
  if (!turn) {
    sendRealtimeMessage({ type: "agent_stop", thread_id: place.threadId });
    return;
  }
  turn.stopRequested = true;
  if (turn.invocationId)
    void aiSurfaceAPI.cancelInvocation(turn.invocationId).catch(() => undefined);
}

export function stopAskedBy(threadId: string, byUserId: string) {
  const turn = running.get(threadId);
  if (!turn) return;
  turn.stopRequested = true;
  updateLive(turn, (message) => ({ ...message, stoppedBy: nameIn(turn.place.spaceId, byUserId) }));
  if (turn.invocationId)
    void aiSurfaceAPI.cancelInvocation(turn.invocationId).catch(() => undefined);
}

export function connectionChanged(connectionId: string) {
  for (const turn of [...running.values()]) {
    if (turn.connectionId === connectionId || turn.finished) continue;
    turn.finished = true;
    if (turn.invocationId)
      void aiSurfaceAPI.cancelInvocation(turn.invocationId).catch(() => undefined);
    turn.unsubscribe?.();
    if (turn.storeTimer) clearTimeout(turn.storeTimer);
    if (turn.liveTimer) clearTimeout(turn.liveTimer);
    running.delete(turn.place.threadId);
    dropLive(turn.place.threadId, turn.nonce);
    notify({
      message: "The connection to the Space dropped, so the agent's turn stopped.",
      tone: "error",
    });
  }
}

async function versionOf(target: ThreadFolderTarget, turnNonce: string): Promise<number | null> {
  let before: number | undefined;
  for (let page = 0; page < 50; page += 1) {
    const versions = await threadFolderVersions(target, { before, limit: 100 });
    const found = versions.find((item) => item.turn_nonce === turnNonce);
    if (found) return found.version;
    if (versions.length < 100) return null;
    before = versions[versions.length - 1]!.version;
  }
  return null;
}

async function forgetSharedSession(place: ThreadPlace, connectionId: string) {
  const row = await threadAPI.session(place.spaceId, place.channelId, place.threadId);
  const body: SessionBody = { v: 1, engine: "", sessionId: "", deviceId: "" };
  const version = row.version + 1;
  const sealed = await sealJSON(place, { kind: "session", version }, body);
  await threadAPI.putSession(place.spaceId, place.channelId, place.threadId, {
    ...sealed,
    version,
    expected: row.version,
    connection_id: connectionId,
  });
  await invoke("engine_chat_clear", { account: agentAccountId(), conversation: place.threadId });
}

async function pointArtifacts(threadId: string, runIds: string[], forward: boolean) {
  const ids = runIds.filter(Boolean);
  if (!ids.length) return;
  try {
    const moved = await invoke<{ moved: number; elsewhere: string[] }>("thread_turn_artifacts", {
      conversationId: threadId,
      runIds: ids,
      forward,
    });
    if (moved.elsewhere.length)
      notify({ message: "Artifacts from turns run on other computers were left as they are." });
  } catch (error) {
    notify({
      message: `The folder moved, but its artifacts couldn't follow: ${errorText(error)}`,
      tone: "error",
    });
  }
}

async function storeMove(
  place: ThreadPlace,
  body: {
    client_nonce: string;
    to_turn_nonce: string;
    folder_version: number;
    connection_id: string;
  },
) {
  const store = () => threadAPI.move(place.spaceId, place.channelId, place.threadId, body);
  const stored = await store().catch((error: unknown) => {
    if (error instanceof SpaceRequestError && error.status < 500) throw error;
    return store();
  });
  await rememberRow(place, stored.message);
}

export async function moveThreadFolder(place: ThreadPlace, to: string) {
  if (running.has(place.threadId)) throw new Error(waitLine);
  const entry = useThreadStore.getState().threads[place.threadId];
  if (!entry) throw new Error("This thread isn't open.");
  const positions = threadPositions(entry.messages);
  const index = positions.chain.findIndex((turn) => turn.nonce === to);
  if (index < 0 || index === positions.current) return;
  const back = index < positions.current;
  const moved = turnsBetween(positions, index);
  const connectionId = connectionOrThrow();
  const target = folderOf(place);
  setTurnsMoving(place.threadId, true);
  try {
    const version = await versionOf(target, to);
    if (version === null)
      throw new Error("This turn's folder wasn't saved, so the thread can't go back to it.");
    await threadAPI
      .lease(place.spaceId, place.channelId, place.threadId, connectionId)
      .catch((error: unknown) => {
        if (error instanceof SpaceRequestError && error.code === "busy") throw new Error(waitLine);
        throw error;
      });
    try {
      const nonce = newNonce("move");
      const previous = (await threadFolderVersions(target, { limit: 1 }))[0]?.version;
      await threadFolderRestore(target, version, nonce, connectionId)
        .catch((error: unknown) => {
          throw new Error(`The thread's folder couldn't move: ${errorText(error)}`);
        })
        .finally(() => folderSynced(place.threadId));
      const runIds = moved.map((turn) => turn.invocationId);
      await pointArtifacts(place.threadId, runIds, !back);
      await forgetSharedSession(place, connectionId).catch(() => undefined);
      try {
        await storeMove(place, {
          client_nonce: nonce,
          to_turn_nonce: to,
          folder_version: version,
          connection_id: connectionId,
        });
      } catch (error) {
        if (previous !== undefined)
          await threadFolderRestore(target, previous, newNonce("unmove"), connectionId)
            .catch(() =>
              notify({
                message:
                  "The move couldn't be saved, and the thread's folder couldn't be put back.",
                tone: "error",
              }),
            )
            .finally(() => folderSynced(place.threadId));
        await pointArtifacts(place.threadId, runIds, back);
        throw error;
      }
    } finally {
      await threadAPI
        .release(place.spaceId, place.channelId, place.threadId, connectionId)
        .catch(() => undefined);
    }
  } finally {
    setTurnsMoving(place.threadId, false);
  }
}
