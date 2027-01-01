import {
  interruptedTurn,
  turnIsOver,
  type ConversationTurn,
} from "@misty/agent-kit/conversation/savedTurns";
import {
  conversationTopic,
  listTurns,
  turnsSince,
} from "@misty/agent-kit/conversation/conversationsApi";
import { subscribeAccountEvents } from "@api/accountEvents";
import { apiRequest } from "@api/client/request";
import { subscribeToAiInvocation, threads } from "@features/agents/transcript";
import {
  savedConversations,
  uploadSoon,
  useSessionRegistry,
  type ConversationDetails,
} from "@features/agents/sessions";
import { registerSyncFlusher, syncStatusActions } from "@features/account/sync";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { failureText } from "@features/build/worktrees";
import { forgetAside } from "@features/build/composer/setAside";
import { followElsewhere, type Place } from "./elsewhere/runElsewhere";
import { nativeSessionId } from "./runPrompt";
import { handleInvocationEvent, syncRegistryStatus } from "./sessionEvents";
import {
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
} from "./workspaceStructuredSessionStore";

const savePauseMs = 2_000;

interface Tracked {
  account: string;
  details: ConversationDetails;
}

const tracked = new Map<string, Tracked>();
const written = new Map<string, ConversationTurn>();
const timers = new Map<string, ReturnType<typeof setTimeout>>();
/** What was last saved about each conversation itself. */
const described = new Map<string, string>();
/** The turns this window follows by their run. */
const followed = new Set<string>();
/** The turns this computer's host runs. It saves them itself. */
const keptByHost = new Set<string>();
let queue: Promise<unknown> = Promise.resolve();
let settling: Promise<void> = Promise.resolve();
let stopWatching: (() => void) | undefined;

const turnsOf = (conversation: string) =>
  useWorkspaceStructuredSessionStore.getState().sessions[conversation]?.runs ?? [];

/** The host saves this turn, so the window never does. */
export const hostKeeps = (runId: string) => void keptByHost.add(runId);

/** A turn has a passing ID until its agent starts, so it is saved then, or when it ends before that. */
const unwritten = (conversation: string) =>
  turnsOf(conversation).filter(
    (turn) =>
      !keptByHost.has(turn.run.id) &&
      written.get(turn.run.id) !== turn &&
      (turnIsOver(turn.status) || !turn.run.id.startsWith("wrun_")),
  );

/** Saves happen one after another, so an older copy never lands on a newer one. */
function inOrder<T>(work: () => Promise<T>): Promise<T | undefined> {
  const next = queue.then(work).catch((error: unknown) => {
    console.warn("A conversation could not be saved.", error);
    return undefined;
  });
  queue = next;
  return next;
}

function flush(conversation: string): Promise<unknown> {
  clearTimeout(timers.get(conversation));
  timers.delete(conversation);
  return inOrder(async () => {
    const entry = tracked.get(conversation);
    const turns = unwritten(conversation);
    if (!entry) return;
    const about = JSON.stringify(entry.details);
    // A conversation nobody wrote in yet isn't kept.
    const isNew = described.get(conversation) !== about && turnsOf(conversation).length > 0;
    if (!turns.length && !isNew) return;
    // Only turns are sent, and sending them is what says it is done.
    if (turns.length)
      syncStatusActions.markSyncing(conversation, {
        kind: "thread",
        title: entry.details.title || "Thread",
        pendingCount: turns.length,
      });
    try {
      await savedConversations.save(entry.account, entry.details, turns);
      for (const turn of turns) written.set(turn.run.id, turn);
      described.set(conversation, about);
      uploadSoon();
    } catch (cause) {
      syncStatusActions.markSyncError(conversation, failureText(cause), {
        kind: "thread",
        title: entry.details.title || "Thread",
        pendingCount: turns.length,
      });
      throw cause;
    }
  });
}

function watch() {
  stopWatching ??= useWorkspaceStructuredSessionStore.subscribe((state, previous) => {
    for (const conversation of tracked.keys()) {
      const runs = state.sessions[conversation]?.runs;
      const before = previous.sessions[conversation]?.runs;
      if (!runs || runs === before) continue;
      const waiting = unwritten(conversation);
      if (!waiting.length) {
        if (!before?.length) void flush(conversation);
        continue;
      }
      const known = new Set(before?.map((turn) => turn.run.id));
      // A new request, a question and an ending are saved at once. Text that is still arriving can wait.
      if (waiting.some((turn) => turn.status !== "running" || !known.has(turn.run.id)))
        void flush(conversation);
      else if (!timers.has(conversation))
        timers.set(
          conversation,
          setTimeout(() => void flush(conversation), savePauseMs),
        );
    }
  });
}

/** Saves this conversation's turns from now on, also after its page closes. */
export function trackConversation(account: string, details: ConversationDetails) {
  if (!savedConversations.available() || !account) return;
  tracked.set(details.id, { account, details });
  registerSyncFlusher(
    `session:${details.id}`,
    async () => {
      await flush(details.id);
      uploadSoon();
    },
    details.id,
  );
  watch();
  void flush(details.id);
}

/** Moves saved turns when a new conversation gets its lasting ID. */
export function moveSavedConversation(from: string, to: string) {
  const entry = tracked.get(from);
  if (!entry || from === to) return;
  clearTimeout(timers.get(from));
  timers.delete(from);
  tracked.delete(from);
  void inOrder(() => savedConversations.move(entry.account, from, to));
}

export async function forgetSavedConversation(account: string, conversation: string) {
  clearTimeout(timers.get(conversation));
  timers.delete(conversation);
  tracked.delete(conversation);
  useWorkspaceStructuredSessionStore.getState().resetSession(conversation);
  if (savedConversations.available())
    await inOrder(() => savedConversations.forget(account, conversation));
  await forgetAside(account, conversation);
}

function show(
  conversation: string,
  turns: readonly ConversationTurn[],
  options: { hasOlder?: boolean; newer?: boolean; live?: boolean },
) {
  for (const turn of turns)
    if (options.newer || !written.has(turn.run.id)) written.set(turn.run.id, turn);
  useWorkspaceStructuredSessionStore.getState().showSaved(conversation, turns, options);
}

/** Reads a page of the turns this computer saved: the newest, or the ones before a turn. */
export async function loadSavedTurns(account: string, conversation: string, before?: string) {
  if (!savedConversations.available() || !account) return;
  if (!before) {
    // The host can't use every name a conversation has here, and saves its turns under another one then.
    const { sessionsById } = useSessionRegistry.getState();
    const workspaceId = sessionsById[conversation]?.workspaceId ?? "";
    const thread = await nativeSessionId({ account, workspaceId, conversationId: conversation });
    if (thread !== conversation) await savedConversations.move(account, thread, conversation);
  }
  const page = await savedConversations.page(account, conversation, before);
  show(conversation, page.turns, { hasOlder: page.hasOlder });
}

/** Reads a page of the turns another computer ran, from the server. */
export async function loadServerTurns(conversation: string, before?: string): Promise<number> {
  const page = await listTurns(apiRequest, conversation, before);
  show(conversation, page.turns, { hasOlder: page.hasMore, live: true });
  return page.change;
}

/** Shows a conversation that runs on another computer, and what is added to it, until it is stopped. */
export function followServerTurns(
  account: string,
  conversation: string,
  onProblem: (problem: boolean) => void,
): () => void {
  let stopped = false;
  let change: number | undefined;
  let reading: Promise<void> | undefined;
  let again = false;
  const read = async () => {
    try {
      if (change === undefined) {
        change = await loadServerTurns(conversation);
      } else {
        const page = await turnsSince(apiRequest, conversation, change);
        change = page.change;
        if (page.turns.length) show(conversation, page.turns, { newer: true, live: true });
      }
      if (!stopped) onProblem(false);
    } catch {
      if (!stopped) onProblem(true);
    }
  };
  const update = () => {
    if (stopped) return;
    if (reading) {
      again = true;
      return;
    }
    reading = read().finally(() => {
      reading = undefined;
      if (again) {
        again = false;
        update();
      }
    });
  };
  const stop = subscribeAccountEvents(account, (event) => {
    if (event.topic === "reset" || (event.topic === conversationTopic && event.id === conversation))
      update();
  });
  update();
  return () => {
    stopped = true;
    stop();
  };
}

/** Shows a turn of this computer's host as it goes, from its beginning. */
export function followTurn(account: string, details: ConversationDetails, turn: ConversationTurn) {
  const runId = turn.run.id;
  if (followed.has(runId)) return;
  followed.add(runId);
  runStreamedLength.delete(runId);
  show(details.id, [{ ...turn, events: turn.events.slice(0, 1), nextSeq: 2, status: "running" }], {
    newer: true,
    live: true,
  });
  trackConversation(account, details);
  const stop = subscribeToAiInvocation(runId, {
    onEvent: (event) => {
      handleInvocationEvent(details.id, runId, event, account, details.id);
      const now = turnsOf(details.id).find((item) => item.run.id === runId);
      if (now && !turnIsOver(now.status)) return;
      followed.delete(runId);
      queueMicrotask(() => stop());
    },
    onError: () => {
      followed.delete(runId);
      queueMicrotask(() => stop());
      void showSavedTurn(account, details.id, runId).catch(() => undefined);
    },
  });
}

export const isFollowed = (runId: string) => followed.has(runId);

/** Shows a turn of the host the way it was saved, when it is over. */
export async function showSavedTurn(account: string, conversation: string, runId: string) {
  const { turns } = await savedConversations.page(account, conversation);
  const turn = turns.find(({ run }) => run.id === runId);
  if (!turn || !turnIsOver(turn.status) || followed.has(runId)) return;
  show(conversation, [turn], { newer: true });
  const failed = turn.events.findLast(({ kind }) => kind === "failed");
  syncRegistryStatus(
    conversation,
    turn.status === "failed" ? "needs_you" : "idle",
    String(failed?.payload.error ?? ""),
  );
}

/** Goes on with a turn of an agent on another computer. What was saved stays in sight until that one answers. */
async function resumeElsewhere(
  account: string,
  details: ConversationDetails,
  turn: ConversationTurn,
  place: Place,
) {
  const runId = turn.run.id;
  runStreamedLength.delete(runId);
  show(details.id, [turn], { newer: true, live: true });
  trackConversation(account, details);
  const again = {
    ...turn,
    events: turn.events.slice(0, 1),
    nextSeq: 2,
    status: "running" as const,
  };
  const { error } = await followElsewhere(
    runId,
    place,
    (event) => handleInvocationEvent(details.id, runId, event, account, details.id),
    () => show(details.id, [again], { newer: true, live: true }),
  ).catch((cause: unknown) => ({ error: failureText(cause) }));
  const now = turnsOf(details.id).find((item) => item.run.id === runId);
  if (!error || !now || turnIsOver(now.status)) return;
  useWorkspaceStructuredSessionStore
    .getState()
    .appendEvent(details.id, runId, "failed", { error }, { status: "failed", clearActive: true });
  syncRegistryStatus(details.id, "needs_you", error);
}

async function endTurn(account: string, details: ConversationDetails, turn: ConversationTurn) {
  const shown = turnsOf(details.id).find((item) => item.run.id === turn.run.id);
  const ended = interruptedTurn(shown ?? turn, new Date().toISOString());
  await inOrder(() => savedConversations.save(account, details, [ended]));
  if (shown) show(details.id, [ended], { newer: true, live: true });
  syncRegistryStatus(details.id, "idle", "");
  uploadSoon();
}

/**
 * Picks up the turns of agents on other computers that were open when Misty last closed, and ends the ones an older
 * Misty left open here. What this computer's host runs is followed by `followThreads`.
 */
export function settleOpenTurns(account: string): Promise<void> {
  // Two at once would both follow the same turn, and it would say everything twice.
  settling = settling.catch(() => undefined).then(() => settle(account));
  return settling;
}

async function settle(account: string): Promise<void> {
  if (!savedConversations.available()) return;
  // Without an answer it isn't known what still runs here.
  const open = await threads.open().catch(() => undefined);
  const runsHere = new Set(open?.tickets.map(({ id }) => id));
  for (const { details, turn } of await savedConversations.unfinished(account)) {
    const here = turnsOf(details.id).find((item) => item.run.id === turn.run.id);
    const { activeRunId } =
      useWorkspaceStructuredSessionStore.getState().sessions[details.id] ?? {};
    // A page that shows the conversation may have read the turn already. That doesn't follow it yet.
    if (here && (turnIsOver(here.status) || activeRunId === turn.run.id)) continue;
    const folder = parseRemoteFolder(details.folder);
    if (folder) {
      if (followed.has(turn.run.id)) continue;
      // Its computer may be away for long, and the other turns don't wait for that.
      const session = await nativeSessionId({
        account,
        workspaceId: details.workspaceId,
        conversationId: details.id,
      });
      void resumeElsewhere(account, details, turn, { folder, session });
    } else if (open?.account === account && !runsHere.has(turn.run.id)) {
      await endTurn(account, details, turn);
    }
  }
}

/** For tests. */
export function resetSessionSaving() {
  for (const timer of timers.values()) clearTimeout(timer);
  for (const kept of [tracked, written, timers, described, followed, keptByHost]) kept.clear();
  stopWatching?.();
  stopWatching = undefined;
  queue = Promise.resolve();
  settling = Promise.resolve();
}
