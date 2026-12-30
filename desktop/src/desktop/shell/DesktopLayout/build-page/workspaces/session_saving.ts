import type { StructuredRunDescriptor } from "@misty/work/bots/structured_transcript";
import {
  interruptedReason,
  interruptedTurn,
  turnIsOver,
  turnStartedAt,
  type ConversationTurn,
} from "@misty/work/conversation/saved_turns";
import {
  conversationTopic,
  listTurns,
  turnsSince,
} from "@misty/work/conversation/conversations_api";
import { subscribeAccountEvents } from "@/api/account_events";
import { apiRequest } from "@/api/client/request";
import { readRunState, subscribeToAiInvocation } from "@/features/agents/transcript";
import { savedConversations, uploadSoon, type ConversationDetails } from "@/features/sessions";
import { registerSyncFlusher, syncStatusActions } from "@/features/sync";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import { forgetAside } from "@/desktop/shell/DesktopLayout/build-page/composer/set_aside";
import { followElsewhere, type Place } from "./elsewhere/run_elsewhere";
import { nativeSessionId } from "./run_prompt";
import { handleInvocationEvent, syncRegistryStatus } from "./session_events";
import {
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
} from "./workspace_structured_session_store";

const savePauseMs = 2_000;

interface Tracked {
  account: string;
  details: ConversationDetails;
}

const tracked = new Map<string, Tracked>();
const written = new Map<string, ConversationTurn>();
const timers = new Map<string, ReturnType<typeof setTimeout>>();
/** The turns this window follows by their run. */
const followed = new Set<string>();
let queue: Promise<unknown> = Promise.resolve();
let settling: Promise<void> = Promise.resolve();
let stopWatching: (() => void) | undefined;

const turnsOf = (conversation: string) =>
  useWorkspaceStructuredSessionStore.getState().sessions[conversation]?.runs ?? [];

/** A turn has a passing ID until its agent starts, so it is saved then, or when it ends before that. */
const unwritten = (conversation: string) =>
  turnsOf(conversation).filter(
    (turn) =>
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
    if (!entry || !turns.length) return;
    syncStatusActions.markSyncing(conversation, {
      kind: "thread",
      title: entry.details.title || "Thread",
      pendingCount: turns.length,
    });
    try {
      await savedConversations.save(entry.account, entry.details, turns);
      for (const turn of turns) written.set(turn.run.id, turn);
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
      if (!waiting.length) continue;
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
  if (unwritten(details.id).length) void flush(details.id);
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

/** Follows a turn whose agent kept working while this window was closed or reloaded. */
function resumeTurn(account: string, details: ConversationDetails, turn: ConversationTurn) {
  const runId = turn.run.id;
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
      void endTurn(account, details, turn);
    },
  });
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

/** Finds a turn this computer saved, starting at the newest. */
async function savedTurn(account: string, conversation: string, run: StructuredRunDescriptor) {
  await queue;
  const startedAt = Date.parse(run.created_at ?? "") || 0;
  let before: string | undefined;
  for (;;) {
    const page = await savedConversations.page(account, conversation, before);
    const found = page.turns.find((turn) => turn.run.id === run.id);
    const [oldest] = page.turns;
    if (found || !page.hasOlder || !oldest || turnStartedAt(oldest) < startedAt) return found;
    before = oldest.run.id;
  }
}

const wasCutOff = ({ events }: ConversationTurn) =>
  events.at(-1)?.payload.reason === interruptedReason;

/**
 * Puts a turn that ran while no window was open into its conversation. `settleOpenTurns` then follows it by its run.
 * Answers whether the whole turn is saved, so doing it twice changes nothing.
 */
export async function keepOwnTurn(
  account: string,
  details: ConversationDetails,
  run: StructuredRunDescriptor,
): Promise<boolean> {
  const here = turnsOf(details.id).find((turn) => turn.run.id === run.id);
  const turn = here ?? (await savedTurn(account, details.id, run));
  if (!turn || wasCutOff(turn)) {
    const timestamp = run.created_at ?? new Date().toISOString();
    const opened: ConversationTurn = {
      run,
      events: [{ run_id: run.id, seq: 1, kind: "accepted", timestamp, payload: {} }],
      nextSeq: 2,
      status: "running",
    };
    const kept = await inOrder(() => savedConversations.save(account, details, [opened]));
    if (here) show(details.id, [opened], { newer: true });
    // The conversation was deleted, so there is nothing to put it in.
    return kept === false;
  }
  // One that is shown here is saved a little later.
  return turnIsOver(turn.status) && (!here || written.get(run.id) === here);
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
 * Picks up the turns that were open when Misty last closed. Agents that still work are followed,
 * and the rest are ended, so no device shows them as working.
 */
export function settleOpenTurns(account: string): Promise<void> {
  // Two at once would both follow the same turn, and it would say everything twice.
  settling = settling.catch(() => undefined).then(() => settle(account));
  return settling;
}

async function settle(account: string): Promise<void> {
  if (!savedConversations.available()) return;
  for (const { details, turn } of await savedConversations.unfinished(account)) {
    const here = turnsOf(details.id).find((item) => item.run.id === turn.run.id);
    const { activeRunId } =
      useWorkspaceStructuredSessionStore.getState().sessions[details.id] ?? {};
    // A page that shows the conversation may have read the turn already. That doesn't follow it yet.
    if (here && (turnIsOver(here.status) || activeRunId === turn.run.id)) continue;
    if (followed.has(turn.run.id)) continue;
    const folder = parseRemoteFolder(details.folder);
    if (folder) {
      // Its computer may be away for long, and the other turns don't wait for that.
      const session = await nativeSessionId({
        account,
        workspaceId: details.workspaceId,
        conversationId: details.id,
      });
      void resumeElsewhere(account, details, turn, { folder, session });
      continue;
    }
    const state = await readRunState(turn.run.id).catch(() => undefined);
    if (state === "missing") await endTurn(account, details, turn);
    else if (state) resumeTurn(account, details, turn);
  }
}

/** For tests. */
export function resetSessionSaving() {
  for (const timer of timers.values()) clearTimeout(timer);
  for (const kept of [tracked, written, timers, followed]) kept.clear();
  stopWatching?.();
  stopWatching = undefined;
  queue = Promise.resolve();
  settling = Promise.resolve();
}
