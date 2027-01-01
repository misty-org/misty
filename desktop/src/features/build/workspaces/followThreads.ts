import { turnIsOver, type ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { threads, type ThreadNews, type ThreadTicket } from "@features/agents/transcript";
import {
  parseBotWorkspaceId,
  uploadSoon,
  useSessionRegistry,
  type AgentSession,
  type ConversationDetails,
} from "@features/agents/sessions";
import { sanitizePersistedSettings } from "./queuedPromptSettings";
import { nativeSessionId } from "./runPrompt";
import { sessionOf } from "./runnableSessions";
import { syncRegistryStatus } from "./sessionEvents";
import { followTurn, hostKeeps, isFollowed, showSavedTurn } from "./sessionSaving";
import {
  keptByHost,
  useWorkspaceStructuredSessionStore,
  type PersonalQueuedPrompt,
} from "./workspaceStructuredSessionStore";

const store = () => useWorkspaceStructuredSessionStore.getState();

const isOver = ({ state }: ThreadTicket) =>
  state === "done" || state === "failed" || state === "stopped" || state === "unknown";

const chatsOf = (account: string): AgentSession[] =>
  Object.values(useSessionRegistry.getState().sessionsById).filter(
    (session) => session.account === account && !parseBotWorkspaceId(session.workspaceId),
  );

/** The chat that shows a thread. */
async function chatOf(account: string, thread: string): Promise<AgentSession | undefined> {
  const chats = chatsOf(account);
  const known = chats.find(({ sessionId }) => sessionId === thread);
  if (known) return known;
  for (const chat of chats) {
    const { workspaceId, sessionId } = chat;
    const named = await nativeSessionId({ account, workspaceId, conversationId: sessionId });
    if (named === thread) return chat;
  }
  return undefined;
}

/** Waits until this window knows the account's chats. */
export function chatsKnown(signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    if (useSessionRegistry.getState().hydrated || signal.aborted) return resolve();
    const done = () => {
      stop();
      resolve();
    };
    const stop = useSessionRegistry.subscribe(({ hydrated }) => {
      if (hydrated) done();
    });
    signal.addEventListener("abort", done, { once: true });
  });
}

const waitingItem = (ticket: ThreadTicket): PersonalQueuedPrompt => ({
  id: ticket.id,
  text: ticket.work.shown,
  position: ticket.position,
  ownerUserId: ticket.account,
  createdAt: ticket.createdAt,
  settings: sanitizePersistedSettings(ticket.settings),
  files: ticket.work.files?.map(({ name, mime }) => ({ name, mimeType: mime })),
  ...(ticket.why
    ? { deliveryState: "after_turn" as const, statusNote: ticket.why }
    : { deliveryState: "queued" as const }),
});

/** Only what the person sent themselves is theirs to change. The rest goes on by itself. */
const isTheirs = (ticket: ThreadTicket) => ticket.startedBy === "person";

const turnOf = (chat: AgentSession, ticket: ThreadTicket): ConversationTurn => {
  const timestamp = new Date(ticket.startedAt ?? ticket.createdAt).toISOString();
  return {
    run: {
      id: ticket.id,
      owner_user_id: ticket.account,
      actor_kind: ticket.writtenBy.agent ? "bot" : "human",
      session_id: chat.sessionId,
      workspace_id: chat.workspaceId,
      prompt: ticket.work.shown,
      files: ticket.work.files,
      created_at: timestamp,
      ...(ticket.work.byItself ? { by_itself: true } : {}),
    },
    events: [{ run_id: ticket.id, seq: 1, kind: "accepted", timestamp, payload: {} }],
    nextSeq: 2,
    status: "running",
  };
};

/** Shows a ticket where it is now: in the queue, as the turn that runs, or as one that is over. */
async function showTicket(account: string, ticket: ThreadTicket) {
  const chat = await chatOf(account, ticket.thread);
  if (!chat) return;
  hostKeeps(ticket.id);
  const id = chat.sessionId;
  const turn = sessionOf(id)?.runs.find(({ run }) => run.id === ticket.id);
  if (ticket.state === "waiting") {
    // One that was just sent begins at once, unless something keeps it.
    if (turn && !ticket.why && !ticket.held) return;
    if (turn) store().dropRun(id, ticket.id);
    if (isTheirs(ticket)) store().showWaiting(id, [waitingItem(ticket)]);
    return;
  }
  store().cancelQueuedPrompt(id, ticket.id, account);
  uploadSoon();
  if (isOver(ticket)) {
    // A window that follows it hears how it ended, behind everything its agent said.
    if (sessionOf(id) && !isFollowed(ticket.id) && !(turn && turnIsOver(turn.status)))
      await showSavedTurn(account, id, ticket.id);
    return;
  }
  if (isFollowed(ticket.id) || (turn && turnIsOver(turn.status))) return;
  const settings = sanitizePersistedSettings(ticket.settings);
  if (ticket.state === "checking" || ticket.state === "sending") {
    if (!turn) store().showSaved(id, [turnOf(chat, ticket)], { newer: true, live: true });
  } else {
    const details: ConversationDetails = {
      id,
      workspaceId: chat.workspaceId,
      engineId: chat.provider,
      title: chat.agentName,
      folder: ticket.folder,
    };
    followTurn(account, details, turn ?? turnOf(chat, ticket));
  }
  if (settings && sessionOf(id)?.activeRunId === ticket.id)
    store().setActiveTurnSettings(id, settings);
}

async function showQueue(account: string, thread: string, tickets: readonly ThreadTicket[]) {
  const chat = await chatOf(account, thread);
  if (!chat) return;
  const waiting = tickets.filter((ticket) => ticket.state === "waiting" && isTheirs(ticket));
  const runs = sessionOf(chat.sessionId)?.runs ?? [];
  store().showWaiting(
    chat.sessionId,
    waiting.filter(({ id }) => !runs.some(({ run }) => run.id === id)).map(waitingItem),
    { all: true },
  );
}

/** Shows everything that waits and runs, as the host knows it now. */
async function showAll(account: string, signal: AbortSignal) {
  await chatsKnown(signal);
  const open = await threads.open();
  if (signal.aborted || open.account !== account) return;
  const byThread = new Map<string, ThreadTicket[]>();
  for (const ticket of open.tickets)
    byThread.set(ticket.thread, [...(byThread.get(ticket.thread) ?? []), ticket]);
  const shown = new Set<string>();
  for (const [thread, tickets] of byThread) {
    await showQueue(account, thread, tickets);
    shown.add((await chatOf(account, thread))?.sessionId ?? "");
  }
  for (const [id, { queue }] of Object.entries(store().sessions))
    if (!shown.has(id) && queue.some(keptByHost)) store().showWaiting(id, [], { all: true });
  for (const ticket of open.tickets)
    if (ticket.state !== "waiting") await showTicket(account, ticket);
  // A turn can have ended while no window listened.
  for (const { sessionId, status, activeDeviceId } of chatsOf(account))
    if (
      status === "working" &&
      activeDeviceId === "local" &&
      !shown.has(sessionId) &&
      !sessionOf(sessionId)?.activeRunId
    )
      syncRegistryStatus(sessionId, "idle", "");
}

/** Keeps this window's chats the same as the threads of this computer's host. Every window does this for itself. */
export function followThreads(account: string): () => void {
  const closing = new AbortController();
  const { signal } = closing;
  // One after another, so an older state never lands on a newer one.
  let going: Promise<unknown> = Promise.resolve();
  const next = (work: () => Promise<unknown>) => {
    going = going
      .then(() => (signal.aborted ? undefined : work()))
      .catch((error: unknown) => console.warn("A thread could not be shown.", error));
  };
  const hear = async (news: ThreadNews) => {
    switch (news.type) {
      case "ticket":
        if (news.ticket.account === account) await showTicket(account, news.ticket);
        break;
      case "queue":
        await showQueue(account, news.thread, news.tickets);
        break;
      case "removed": {
        const chat = await chatOf(account, news.thread);
        if (chat) store().cancelQueuedPrompt(chat.sessionId, news.ticket, account);
        break;
      }
      case "step_ended": {
        const chat = await chatOf(account, news.thread);
        if (chat && sessionOf(chat.sessionId))
          await showSavedTurn(account, chat.sessionId, news.ticket);
        break;
      }
      case "connected":
      case "shown":
        await showAll(account, signal);
        break;
      default:
    }
  };
  const stop = threads.follow((news) => next(() => hear(news)));
  next(() => showAll(account, signal));
  // A chat that is listed only now may have a turn that runs already.
  const stopChats = useSessionRegistry.subscribe(({ sessionsById, hydrated }, before) => {
    if (!hydrated || !before.hydrated || sessionsById === before.sessionsById) return;
    if (Object.keys(sessionsById).some((id) => !before.sessionsById[id]))
      next(() => showAll(account, signal));
  });
  return () => {
    closing.abort();
    stop();
    stopChats();
  };
}
