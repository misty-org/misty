import { getCurrentWindow } from "@tauri-apps/api/window";
import { notify } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useUserStore } from "@/features/account/core";
import { APIRequestError } from "@/api/client";
import { realtimeConnectionId, sendRealtimeMessage } from "@/api/realtime/realtime_extras";
import {
  holdThroughHost,
  hostConnectionId,
  releaseThroughHost,
  sendThroughHost,
  storeTurnThroughHost,
} from "./host_realtime";
import { spaceMembers } from "@/features/agents/spaces-gateway/spaces_gateway";
import {
  threadFolderPull,
  threadFolderPush,
  threadFolderRestore,
  threadFolderVersions,
  type ThreadFolderTarget,
} from "./thread_folder";
import {
  runtimeAiAPI as aiSurfaceAPI,
  subscribeAgentsInvocation as subscribeToAiInvocation,
} from "@/features/agents/agents_runtime";
import { admitLocalTurn } from "@/features/agents/local_run";
import { turnModes } from "@/features/agents/plans/agent_collaboration";
import { chatDeviceGrants } from "@/features/agents/personal/device_grants";
import { applySession, cachedDeviceId, historyFor, saveSession } from "./thread_session";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { listPersonalAgents } from "@/features/agents/personal/personal_agents_api";
import { fromSpace } from "@/features/agents/personal/agent_definition";
import { spaceAgentsAPI } from "@/features/agents/api/space_agents";
import { computerKit, kitOf, missingKit, missingKitLine } from "@/features/agents/kit/agent_kit";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type { RunningTurn } from "./running_turn";
import type { AgentProfile } from "@/shared/schemas";
import { folderSynced } from "@/features/agents/context-panel/folder_synced";
import { noteThreadFolderPending, noteThreadFolderPushed } from "./thread_folder_sync";
import { setTurnsMoving } from "@/features/agents/conversations/view/thread_rewind";
import { forgetSharedSession, pointArtifacts, storeMove, versionOf } from "./thread_folder_move";
import { threadAPI } from "./thread_api";
import { useChannelDevicesStore, useHostedRunsStore } from "./channel_hosting";
import { decodeBody, newNonce, personBody, stayedList, storedMessage } from "./thread_body";
import {
  addPending,
  dropLive,
  patchThreadRow,
  refreshQueue,
  rememberRow,
  setLive,
  settlePending,
  threadRowOf,
  useThreadStore,
} from "./thread_store";
import { blankTurnMessage, endingEvents, reduceTurnMessage, sharedEvent } from "./turn_reducer";
import { threadPositions, turnsBetween } from "./thread_moves";
import { maySteerHere } from "./turn_stopper";
import { fitTurnBody, liveParts, packLiveFrames, type LiveFrame } from "./turn_frames";
import { noteRanThread } from "@/features/agents/threads/last_ran_thread";
import { storedMessage as itemizedMessage } from "@/features/agents/turns/turn_body";
import { itemsFromV1 } from "@/features/agents/turns/turn_items";
import { engineOutputOf, turnItemsOf } from "@/features/agents/turns/turn_items_store";
import type { Item } from "@/features/agents/turns/turn_item_types";
import type {
  AgentQueueEntryRow,
  AgentSent,
  CoreTaskRef,
  LiveBody,
  OpenedQueueEntry,
  PersonBody,
  ThreadPlace,
  TurnBody,
} from "./thread_types";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";

const liveEvery = 120;
const storeEvery = 2_000;
const finishWaitMs = 60_000;

const running = new Map<string, RunningTurn>();

export const myId = () => {
  const user = useUserStore.getState();
  return user.me?.id || user.accountId || "";
};

export function nameIn(spaceId: string, userId: string | null | undefined): string {
  if (!userId) return "Someone";
  if (userId === myId()) return useUserStore.getState().me?.username || "You";
  return spaceMembers(spaceId)?.find((member) => member.user_id === userId)?.name || "Someone";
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

function noteTurn(turn: RunningTurn, note: string) {
  updateLive(turn, (message) => ({ ...message, notes: [...(message.notes ?? []), note] }));
}

async function agentFor(spaceId: string, agentId: string) {
  const cached = usePersonalAgentsStore.getState().agents.find((item) => item.id === agentId);
  if (cached) return { agent: cached, stored: true };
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

function turnItems(turn: RunningTurn, message: GlobalAiMessage, done: boolean): Item[] {
  const items = turnItemsOf(turn.invocationId);
  if (items.length) return items;
  return itemsFromV1({
    turnId: turn.invocationId || turn.nonce,
    threadId: turn.place.threadId,
    content: message.content,
    reasoning: message.reasoning,
    progress: message.progress,
    done,
  });
}

function turnBody(turn: RunningTurn, done: boolean): TurnBody {
  const message = liveMessage(turn) ?? blankTurnMessage(turn.nonce, new Date().toISOString());
  const items = turnItems(turn, message, done);
  const body: TurnBody = {
    v: 2,
    invocationId: turn.invocationId ?? "",
    message: itemizedMessage(storedMessage(message), items),
    items,
    liveSeq: turn.liveSeq,
    done,
  };
  return fitTurnBody(body);
}

function sendLive(turn: RunningTurn) {
  if (turn.liveTimer) clearTimeout(turn.liveTimer);
  turn.liveTimer = undefined;
  const events = turn.waiting;
  const outputs = turn.outputs;
  turn.waiting = [];
  turn.outputs = [];
  if ((!events.length && !outputs.length) || !turn.invocationId) return;
  const invocationId = turn.invocationId;
  const createdAt = liveMessage(turn)?.createdAt ?? new Date().toISOString();
  const empty = (): LiveFrame => ({
    v: 2,
    invocationId,
    createdAt,
    events: [],
    upserts: [],
    deltas: [],
  });
  const frames = packLiveFrames(liveParts(events, outputs, turn.itemized), empty);
  for (const part of frames) {
    turn.liveSeq += 1;
    const body: LiveBody = { ...part, seq: turn.liveSeq };
    turn.sending = turn.sending
      .then(async () => {
        const frame = {
          type: "agent_turn_event",
          thread_id: turn.place.threadId,
          turn_nonce: turn.nonce,
          event: body,
        };
        if (turn.connectionId === hostConnectionId()) await sendThroughHost(frame);
        else sendRealtimeMessage(frame);
      })
      .catch(() => undefined);
  }
}

async function storeTurn(turn: RunningTurn, done: boolean): Promise<boolean> {
  const previous = turn.storing ?? Promise.resolve();
  const next = previous
    .catch(() => undefined)
    .then(async () => {
      const { place } = turn;
      const body = turnBody(turn, done);
      const viaHost = hostConnectionId() !== null && hostConnectionId() === turn.connectionId;
      const wasStored = Boolean(turn.storedId);
      const persist = (storedId?: string) => {
        const payload = storedId
          ? { body, turn_nonce: turn.nonce, connection_id: turn.connectionId, done }
          : {
              body,
              turn_nonce: turn.nonce,
              connection_id: turn.connectionId,
              reply_to: turn.replyTo || undefined,
              done,
            };
        return viaHost
          ? storeTurnThroughHost<Awaited<ReturnType<typeof threadAPI.postTurn>>>(
              place,
              payload,
              storedId,
            )
          : storedId
            ? threadAPI.patchTurn(place.spaceId, place.channelId, place.threadId, storedId, payload)
            : threadAPI.postTurn(place.spaceId, place.channelId, place.threadId, payload);
      };
      let answer = await persist(turn.storedId);
      turn.storedId = answer.message.id;
      if (done && answer.lease && !wasStored) {
        answer = await persist(turn.storedId);
        turn.storedId = answer.message.id;
      }
      if (done) await rememberRow(place, answer.message);
      return !answer.lease;
    });
  turn.storing = next.then(
    () => undefined,
    () => undefined,
  );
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
  if (!(error instanceof APIRequestError) || error.code !== "not_runner") return;
  if (turn.finished) return;
  turn.finished = true;
  if (turn.invocationId)
    void aiSurfaceAPI.cancelInvocation(turn.invocationId).catch(() => undefined);
  turn.unsubscribe?.();
  running.delete(turn.place.threadId);
  dropLive(turn.place.threadId, turn.nonce);
  notify({ message: "This device lost the thread's run, so the turn stopped.", tone: "error" });
}

async function pushFolder(turn: RunningTurn) {
  try {
    const pushed = await threadFolderPush(folderOf(turn.place), turn.nonce, turn.connectionId);
    noteThreadFolderPushed(turn.place.threadId, pushed.version);
    if (pushed.stayed_local.length)
      noteTurn(
        turn,
        `These files stayed on the device that ran this turn: ${stayedList(pushed.stayed_local)}.`,
      );
  } catch (error) {
    noteThreadFolderPending(turn.place.threadId);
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
  const finalLive = liveMessage(turn);
  let leaseReleased = false;
  try {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stalled = new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new Error("Saving it took too long.")), finishWaitMs);
    });
    try {
      await Promise.race([
        (async () => {
          await Promise.all([
            turn.pulled ? pushFolder(turn) : undefined,
            sessionVersion !== null
              ? saveSession(turn, sessionVersion).catch(() => undefined)
              : undefined,
          ]);
          leaseReleased = await storeTurn(turn, true);
          if (!leaseReleased) throw new Error("The run lease wasn't released.");
        })(),
        stalled,
      ]);
    } finally {
      clearTimeout(timer);
    }
  } catch (error) {
    notify({
      message: `The turn couldn't be saved to the thread: ${errorText(error)}`,
      tone: "error",
    });
    await threadAPI
      .release(place.spaceId, place.channelId, place.threadId, turn.connectionId)
      .then(() => {
        leaseReleased = true;
      })
      .catch(() => undefined);
  } finally {
    running.delete(place.threadId);
    useHostedRunsStore.getState().remove(place.threadId);
    dropLive(place.threadId, turn.nonce);
    if (leaseReleased && threadRowOf(place.threadId)?.run_message_id === turn.replyTo) {
      patchThreadRow(place.threadId, {
        lease_user_id: null,
        run_message_id: null,
        run_sender_user_id: null,
        active_turn_id: null,
      });
    }
    if (turn.connectionId === hostConnectionId())
      void releaseThroughHost(place).catch(() => undefined);
    if (turn.coreTask) {
      const outcome: "done" | "failed" | "stopped" | "limited" = turn.stopRequested
        ? "stopped"
        : finalLive?.state === "failed"
          ? "failed"
          : "done";
      const snippet = (finalLive?.content ?? "").trim().slice(0, 600);
      const summary = snippet
        ? `Task finished (${outcome}): ${snippet}`
        : `Task finished (${outcome}).`;
      void spacesGateway
        .get()
        .spaceRequest(`/spaces/${encodeURIComponent(turn.coreTask.coreSpaceId)}/core/replies`, {
          method: "POST",
          body: JSON.stringify({
            content: summary,
            meta: {
              report: {
                taskId: turn.coreTask.taskId,
                channelId: place.channelId,
                threadId: place.threadId,
                outcome,
                requestedBy: turn.coreTask.requestedBy || turn.senderUserId,
                requestedByUserId: turn.coreTask.requestedByUserId || turn.senderUserId,
              },
            },
          }),
        })
        .catch(() => undefined);
    }
  }
}

async function runTurn(
  place: ThreadPlace,
  agentId: string,
  person: { id: string; text: string; senderUserId: string; coreTask?: CoreTaskRef },
  connectionId: string,
) {
  const nonce = newNonce("turn");
  const turn: RunningTurn = {
    place,
    runnerUserId: myId(),
    agentId,
    nonce,
    connectionId,
    replyTo: person.id,
    senderUserId: person.senderUserId || myId(),
    coreTask: person.coreTask,
    stopRequested: false,
    liveSeq: 0,
    waiting: [],
    outputs: [],
    itemized: false,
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
    const isHosted = Boolean(person.senderUserId && person.senderUserId !== myId());
    const sessionRequest = threadAPI.session(place.spaceId, place.channelId, place.threadId);
    void sessionRequest.catch(() => undefined);
    const deviceRequest = cachedDeviceId();
    const grantsRequest = isHosted
      ? Promise.resolve([])
      : chatDeviceGrants(place.threadId, false).catch(() => []);
    const starts = !useThreadStore
      .getState()
      .threads[place.threadId]?.messages.some((message) => message.row.kind === "agent");
    const baseModes = turnModes(place.threadId, starts);
    const hostedMode = isHosted
      ? useChannelDevicesStore.getState().hostingModeFor(place.channelId, await deviceRequest)
      : null;
    const modes = isHosted
      ? {
          collaborationMode: baseModes.collaborationMode,
          permissionMode:
            hostedMode === "accept_edits" ? ("accept_edits" as const) : ("ask" as const),
        }
      : baseModes;
    const admitRequest = admitLocalTurn(agentAccountId(), place.threadId, {
      mode: modes.collaborationMode,
      permissionMode: modes.permissionMode,
    }).catch(() => undefined);

    const [found, here] = await Promise.all([agentFor(place.spaceId, agentId), computerKit()]);
    if (!found?.agent.enabled) return fail("This agent isn't in the Space any more.");
    const { agent, stored } = found;
    if (isHosted) {
      useHostedRunsStore.getState().add({
        threadId: place.threadId,
        promptId: person.id,
        channelId: place.channelId,
        spaceId: place.spaceId,
        requesterUserId: person.senderUserId,
        requesterName: nameIn(place.spaceId, person.senderUserId),
        agentName: agent.name,
        startedAt: Date.now(),
      });
    }
    const missing = missingKit(kitOf(agent), agent.engine ?? "", here);
    if (missing.length)
      return fail(`${agent.name} isn't ready on this device. ${missingKitLine(missing, here)}.`);

    const pullFolder = async () => {
      try {
        const pulled = await threadFolderPull(folderOf(place));
        turn.pulled = true;
        return stayedList(pulled.stayed_elsewhere);
      } finally {
        folderSynced(place.threadId);
      }
    };
    const prepare = async () => {
      const [row, device] = await Promise.all([sessionRequest, deviceRequest]);
      return applySession(place, agent.engine ?? "", row, device);
    };

    let elsewhere = "";
    let originDeviceId: string | null = null;
    let deviceContexts: Awaited<typeof grantsRequest> = [];
    try {
      [elsewhere, sessionVersion, originDeviceId, deviceContexts] = await Promise.all([
        pullFolder(),
        prepare(),
        deviceRequest,
        grantsRequest,
        admitRequest,
      ]);
    } catch (error) {
      if (!turn.pulled)
        return fail(`The thread's folder couldn't be brought to this device: ${errorText(error)}`);
      throw error;
    }
    if (elsewhere) noteTurn(turn, `These files stayed on the device that made them: ${elsewhere}.`);
    const asked =
      person.senderUserId && person.senderUserId !== myId()
        ? `${nameIn(place.spaceId, person.senderUserId)} asked:\n${person.text}`
        : person.text;
    const prompt = elsewhere
      ? `${asked}\n\nThese files stayed on the device that made them: ${elsewhere}.`
      : asked;
    const created = await aiSurfaceAPI.createInvocation({
      agentId: agent.id,
      agentDefinition: stored ? undefined : agent,
      hosted: isHosted,
      spaceId: place.spaceId,
      executionMode: "user",
      windowLabel: hasTauriInternals() ? getCurrentWindow().label : undefined,
      mode: "drawer",
      surfaceId: "global",
      trigger: "message",
      prompt,
      historyTurns: historyFor(place, person.id, nameIn),
      originDeviceId: originDeviceId ?? undefined,
      context: [],
      deviceContexts,
      collaborationMode: modes.collaborationMode,
      permissionMode: modes.permissionMode,
      conversationId: place.threadId,
      channelId: place.channelId,
      threadPromptId: person.id,
      idempotencyKey: `thread-turn:${nonce}`,
    });
    turn.invocationId = created.invocationId;
    if (turn.connectionId === hostConnectionId()) {
      // Queue the first checkpoint behind lease registration so the host can bind
      // the server-confirmed prompt to this run. Event subscription stays immediate.
      turn.storing = holdThroughHost(place, created.invocationId).catch(() => undefined);
    }
    updateLive(turn, (message) => ({ ...message, invocationId: created.invocationId }));
    const live = useThreadStore.getState().threads[place.threadId]?.live[nonce];
    if (live) setLive(place.threadId, { ...live, invocationId: created.invocationId });
    if (turn.stopRequested) cancelLocalInvocation(turn, created.invocationId);
    void storeTurn(turn, false).catch((error: unknown) => lostRun(turn, error));
    const version = sessionVersion;
    turn.unsubscribe = subscribeToAiInvocation(created.eventsUrl, {
      onEvent: (event) => {
        if (turn.finished) return;
        const output = engineOutputOf(event);
        if (output) {
          turn.itemized = true;
          turn.outputs.push(output);
          if (!turn.liveTimer) turn.liveTimer = setTimeout(() => sendLive(turn), liveEvery);
          scheduleStore(turn);
          return;
        }
        if (!sharedEvent(event)) return;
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

function connectionOrThrow(hosted = false): string {
  const connectionId = hosted
    ? (hostConnectionId() ?? realtimeConnectionId())
    : realtimeConnectionId();
  if (!connectionId)
    throw new Error("Misty isn't connected to the Space right now. Try again in a moment.");
  return connectionId;
}

function afterSent(
  place: ThreadPlace,
  agentId: string,
  sent: AgentSent,
  connectionId: string,
  person: { text: string; senderUserId: string; coreTask?: CoreTaskRef },
) {
  if (sent.message) void rememberRow(place, sent.message);
  if (sent.queued) void refreshQueue(place).catch(() => undefined);
  if (sent.lease && sent.message)
    void runTurn(
      place,
      agentId,
      {
        ...person,
        id: sent.message.id,
        senderUserId: sent.message.sender_user_id || person.senderUserId,
      },
      connectionId,
    );
}

export async function sendThreadMessage(
  place: ThreadPlace,
  agentId: string,
  text: string,
  options?: { targetDeviceId?: string; coreTask?: CoreTaskRef; nonce?: string },
) {
  const nonce = options?.nonce ?? newNonce("msg");
  const senderUserId = myId();
  addPending(place.threadId, nonce, text, Boolean(options?.nonce));
  try {
    const connectionId = connectionOrThrow();
    const body: PersonBody = {
      v: 1,
      text,
      ...(options?.coreTask ? { coreTask: options.coreTask } : {}),
    };
    const sent = await threadAPI.send(place.spaceId, place.channelId, place.threadId, {
      body,
      client_nonce: nonce,
      connection_id: connectionId,
      ...(options?.targetDeviceId ? { target_device_id: options.targetDeviceId } : {}),
    });
    if (senderUserId !== myId()) return sent;
    if (!sent.message) settlePending(place.threadId, nonce);
    afterSent(place, agentId, sent, connectionId, {
      text,
      senderUserId,
      coreTask: options?.coreTask,
    });
    return sent;
  } catch (error) {
    if (senderUserId === myId()) settlePending(place.threadId, nonce, errorText(error));
    throw error;
  }
}

export async function claimQueued(
  place: ThreadPlace,
  agentId: string,
  entry: Pick<
    AgentQueueEntryRow,
    "id" | "client_nonce" | "sender_user_id" | "body" | "target_device_id" | "revision"
  >,
  text: string,
) {
  const connectionId = connectionOrThrow(Boolean(entry.target_device_id));
  const decoded = decodeBody<PersonBody>(entry.body);
  const body: PersonBody = {
    v: 1,
    text,
    ...(decoded?.coreTask ? { coreTask: decoded.coreTask } : {}),
  };
  const sent = await threadAPI.claim(place.spaceId, place.channelId, place.threadId, entry.id, {
    body,
    connection_id: connectionId,
    ...(entry.revision !== undefined ? { expected_revision: entry.revision } : {}),
  });
  afterSent(place, agentId, sent, connectionId, {
    text,
    senderUserId: entry.sender_user_id,
    coreTask: decoded?.coreTask,
  });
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
    if (error instanceof APIRequestError && error.status === 409) return;
    notify({ message: `Your queued message couldn't start: ${errorText(error)}`, tone: "error" });
  });
}

export async function editQueued(
  place: ThreadPlace,
  entry: OpenedQueueEntry,
  text: string,
  current?: () => boolean,
) {
  if (!current?.() || entry.row.revision !== undefined)
    throw Error("Reopen the queued message to edit it.");
  const { spaceId, channelId, threadId } = place;
  const body = personBody(text, entry.row.body);
  await threadAPI.editQueued(spaceId, channelId, threadId, entry.row.id, { body }, current);
  await refreshQueue(place);
}

export async function withdrawQueued(place: ThreadPlace, entry: OpenedQueueEntry) {
  await threadAPI.withdrawQueued(place.spaceId, place.channelId, place.threadId, entry.row.id);
  await refreshQueue(place);
}

export async function claimHostedNext(
  place: ThreadPlace,
  agentId: string,
  entryId: string,
  targetDeviceId: string,
) {
  if (running.has(place.threadId)) return;
  const ownDevice = await cachedDeviceId();
  if (!ownDevice || ownDevice.toLowerCase() !== targetDeviceId.toLowerCase()) return;
  await refreshQueue(place).catch(() => undefined);
  const entry = useThreadStore
    .getState()
    .threads[place.threadId]?.queue.find((item) => item.row.id === entryId);
  if (!entry || entry.failed || !entry.text.trim()) return;
  await claimQueued(place, agentId, entry.row, entry.text).catch((error: unknown) => {
    if (error instanceof APIRequestError && error.status === 409) return;
    notify({ message: `A hosted message couldn't start: ${errorText(error)}`, tone: "error" });
  });
}

export function stopHostedRunsForChannel(channelId: string) {
  for (const turn of [...running.values()]) {
    if (turn.place.channelId !== channelId) continue;
    if (turn.senderUserId === myId()) continue;
    turn.stopRequested = true;
    if (turn.invocationId)
      void aiSurfaceAPI.cancelInvocation(turn.invocationId).catch(() => undefined);
  }
}

type StopPlace = Pick<ThreadPlace, "spaceId" | "channelId" | "threadId">;

export function runningPromptId(threadId: string) {
  return running.get(threadId)?.replyTo;
}

function stopUnavailable() {
  notify({
    message: "Couldn’t verify the active prompt. Open the thread and check which turn is running.",
    tone: "error",
  });
  return false;
}

function cancelLocalInvocation(turn: RunningTurn, invocationId: string) {
  void aiSurfaceAPI.cancelInvocation(invocationId).catch((error: unknown) => {
    if (turn.finished || running.get(turn.place.threadId) !== turn) return;
    turn.stopRequested = false;
    if (myId() === turn.runnerUserId)
      notify({ message: `Couldn’t stop the turn. ${errorText(error)}`, tone: "error" });
  });
}

function stopLocal(turn: RunningTurn) {
  if (turn.stopRequested) return true;
  turn.stopRequested = true;
  if (turn.invocationId) cancelLocalInvocation(turn, turn.invocationId);
  return true;
}

// Capture the prompt at render time. A delayed click must never target the next lease.
export function stopThreadTurn(place: StopPlace, promptId: string | null | undefined) {
  const me = myId();
  if (!me || !place.threadId || typeof promptId !== "string" || !promptId.trim())
    return stopUnavailable();
  const turn = running.get(place.threadId);
  if (turn) {
    if (
      turn.finished ||
      turn.runnerUserId !== me ||
      turn.replyTo !== promptId ||
      turn.place.spaceId !== place.spaceId ||
      turn.place.channelId !== place.channelId
    )
      return stopUnavailable();
    return stopLocal(turn);
  }
  const row = threadRowOf(place.threadId);
  const entry = useThreadStore.getState().threads[place.threadId];
  if (
    !row ||
    row.space_id !== place.spaceId ||
    row.conversation_id !== place.channelId ||
    row.run_message_id !== promptId ||
    row.run_sender_user_id !== me ||
    row.lease_user_id !== me
  )
    return stopUnavailable();
  if (entry) {
    if (entry.place.spaceId !== place.spaceId || entry.place.channelId !== place.channelId)
      return stopUnavailable();
    const prompt = entry.messages.find(({ row }) => row.id === promptId)?.row;
    if (
      prompt &&
      (prompt.kind !== "person" ||
        prompt.thread_id !== place.threadId ||
        prompt.sender_user_id !== me)
    )
      return stopUnavailable();
  }
  const sent = sendRealtimeMessage({
    type: "agent_stop",
    thread_id: place.threadId,
    message_id: promptId,
  });
  if (!sent) notify({ message: "You’re offline. The stop request wasn’t sent.", tone: "error" });
  return sent;
}

export function stopAskedBy(threadId: string, byUserId: string, promptId: string) {
  const turn = running.get(threadId);
  if (
    !turn ||
    turn.finished ||
    turn.stopRequested ||
    !byUserId ||
    !promptId ||
    byUserId !== myId() ||
    byUserId !== turn.runnerUserId ||
    byUserId !== turn.senderUserId ||
    promptId !== turn.replyTo
  )
    return;
  updateLive(turn, (message) => ({ ...message, stoppedBy: nameIn(turn.place.spaceId, byUserId) }));
  stopLocal(turn);
}

// A task ID is not a message ID. Require its link to the actual person prompt.
export function stopCoreTask(place: StopPlace, taskId: string, requester?: string | null) {
  if (!taskId || !requester) return stopUnavailable();
  const turn = running.get(place.threadId);
  const matches = (task?: CoreTaskRef) =>
    task?.taskId === taskId &&
    task.coreSpaceId === place.spaceId &&
    task.requestedByUserId === requester;
  if (turn) {
    if (!matches(turn.coreTask)) return stopUnavailable();
    return stopThreadTurn(place, turn.replyTo);
  }
  if (requester !== myId()) return stopUnavailable();
  const entry = useThreadStore.getState().threads[place.threadId];
  const prompts = entry?.messages.filter(
    ({ row }) =>
      row.kind === "person" &&
      row.thread_id === place.threadId &&
      row.sender_user_id === requester &&
      matches(decodeBody<PersonBody>(row.body)?.coreTask),
  );
  if (prompts?.length !== 1) return stopUnavailable();
  stopThreadTurn(place, prompts[0]!.row.id);
}

export function runningRunId(threadId: string): string | undefined {
  return running.get(threadId)?.invocationId;
}

// Bind server promotion to the precise, local, non-task invocation in this renderer.
export function queuedSteeringTarget(place: ThreadPlace, invocationId: string, user: string) {
  const turn = running.get(place.threadId);
  if (
    !turn ||
    !invocationId ||
    !turn.replyTo ||
    turn.invocationId !== invocationId ||
    turn.coreTask ||
    !maySteerHere(turn, user) ||
    turn.runnerUserId !== user ||
    turn.senderUserId !== user ||
    myId() !== user ||
    turn.place.spaceId !== place.spaceId ||
    turn.place.channelId !== place.channelId ||
    turn.agentId !== place.agentId ||
    turn.place.projectId !== place.projectId ||
    !turn.connectionId ||
    turn.connectionId !== realtimeConnectionId() ||
    turn.connectionId === hostConnectionId()
  )
    return;
  return { connection_id: turn.connectionId, message_id: turn.replyTo, nonce: turn.nonce };
}

export async function steerThreadTurn(place: ThreadPlace, text: string): Promise<boolean> {
  const turn = running.get(place.threadId);
  if (!turn || !maySteerHere(turn, myId())) return false;
  return invoke<boolean>("engine_steer", {
    runId: turn.invocationId,
    text,
    messageId: newNonce("steer"),
  }).catch(() => false);
}

export function isOwnTurn(threadId: string, nonce: string): boolean {
  return running.get(threadId)?.nonce === nonce;
}

export function connectionChanged(connectionId: string) {
  const host = hostConnectionId();
  loseTurns((turn) => turn.connectionId !== connectionId && turn.connectionId !== host);
}

export function hostConnectionChanged(previous: string | null) {
  if (previous) loseTurns((turn) => turn.connectionId === previous);
}

export function hostLeaseLost(threadId: string) {
  loseTurns(
    (turn) => turn.place.threadId === threadId && turn.connectionId !== realtimeConnectionId(),
  );
}

function loseTurns(lost: (turn: RunningTurn) => boolean) {
  for (const turn of [...running.values()]) {
    if (!lost(turn) || turn.finished) continue;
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
        if (error instanceof APIRequestError && error.code === "busy") throw new Error(waitLine);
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
