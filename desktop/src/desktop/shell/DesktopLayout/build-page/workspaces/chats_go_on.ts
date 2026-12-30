import { notify } from "@misty/ui";
import { engineRunId } from "@/features/agents";
import { chatTurns, type OwnChatTurn } from "@/features/agents/transcript";
import { parseBotWorkspaceId, useSessionRegistry, type AgentSession } from "@/features/sessions";
import { nativeSessionId, runKey, runPrompt } from "./run_prompt";
import { detailsOf, runnable, sessionOf, working, type Owner } from "./runnable_sessions";
import { keepOwnTurn, loadSavedTurns, settleOpenTurns, trackConversation } from "./session_saving";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";

const lookAgainMs = 3_000;
/** The background program gives up on what waits for a chat after a week. */
const waitsAtMostMs = 8 * 24 * 60 * 60 * 1000;

const chatsOf = (account: string): AgentSession[] =>
  Object.values(useSessionRegistry.getState().sessionsById).filter(
    (session) => session.account === account && !parseBotWorkspaceId(session.workspaceId),
  );

const hostSessionOf = (account: string, { workspaceId, sessionId }: AgentSession) =>
  nativeSessionId({ account, workspaceId, conversationId: sessionId });

/** The chat that the background program calls `hostSession`. */
async function chatOf(account: string, hostSession: string): Promise<AgentSession | undefined> {
  const chats = chatsOf(account);
  const known = chats.find(({ sessionId }) => sessionId === hostSession);
  if (known) return known;
  for (const chat of chats) if ((await hostSessionOf(account, chat)) === hostSession) return chat;
  return undefined;
}

/** Waits until nothing runs in a chat. */
export function idle(id: string, signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    if (!working(id) || signal.aborted) return resolve();
    const done = () => {
      stop();
      signal.removeEventListener("abort", done);
      resolve();
    };
    const stop = useWorkspaceStructuredSessionStore.subscribe(() => {
      if (!working(id)) done();
    });
    signal.addEventListener("abort", done);
  });
}

/** Runs what waits for a chat as its next turn, after the turn that runs in it now. */
async function goOn(owner: Owner, hostSession: string, signal: AbortSignal): Promise<void> {
  const { account } = owner;
  const chat = await chatOf(account, hostSession);
  // The background program runs a turn itself when nobody takes it.
  if (!chat || chat.archived) return;
  const id = chat.sessionId;
  await idle(id, signal);
  if (signal.aborted) return;
  const waiting = await chatTurns.take(hostSession);
  if (!waiting) return;
  const { turn, prompt } = waiting;
  let mine = true;
  try {
    const session = await runnable(owner, id);
    await loadSavedTurns(account, id);
    const runId = await engineRunId(runKey(session.workspaceId, turn));
    // Misty closed right as it began here, and this run can't begin again.
    if (sessionOf(id)?.runs.some(({ run }) => run.id === runId)) return;
    // Something typed here went first.
    await idle(id, signal);
    if (signal.aborted) return;
    trackConversation(account, detailsOf(session));
    mine = await chatTurns.run(turn, runId);
    if (!mine || working(id)) return;
    mine = false;
    await runPrompt(session, prompt, { turn, byItself: true });
  } finally {
    // This window can't run the chat, so the background program does.
    if (mine) await chatTurns.run(turn, null).catch(() => undefined);
  }
}

const runOf = (account: string, chat: AgentSession, turn: OwnChatTurn) => ({
  id: turn.run_id,
  owner_user_id: account,
  session_id: chat.sessionId,
  workspace_id: chat.workspaceId,
  prompt: turn.prompt,
  created_at: new Date(turn.started_at * 1000).toISOString(),
  by_itself: true,
});

/** Sends what the owner typed while a turn ran that this window only followed. */
export async function sendTyped(owner: Owner, id: string) {
  const { account } = owner;
  if (working(id) || !sessionOf(id)?.queue.length) return;
  const session = await runnable(owner, id);
  const typed = useWorkspaceStructuredSessionStore.getState().popNextQueuedPrompt(id, account);
  if (typed) void runPrompt(session, typed.text, { files: typed.files, page: typed.page });
}

/**
 * Puts the turns that ran while no window was open into their conversations. Answers false while one of them isn't
 * whole yet, and then it has to be asked again.
 */
export async function showOwnTurns(owner: Owner): Promise<boolean> {
  const { account } = owner;
  const turns = await chatTurns.own();
  const kept: string[] = [];
  for (const turn of turns) {
    const chat = await chatOf(account, turn.session_id);
    if (!chat) {
      // Its conversation was deleted.
      kept.push(turn.run_id);
      continue;
    }
    if (!turn.ready) continue;
    const details = {
      id: chat.sessionId,
      workspaceId: chat.workspaceId,
      engineId: turn.engine || chat.provider,
      title: chat.agentName,
      folder: turn.folder,
    };
    const run = runOf(account, chat, turn);
    if (!(await keepOwnTurn(account, details, run))) continue;
    kept.push(turn.run_id);
    await sendTyped(owner, chat.sessionId).catch((error: unknown) =>
      console.warn("A typed message has to wait.", error),
    );
  }
  if (kept.length < turns.length) await settleOpenTurns(account);
  if (kept.length) await chatTurns.shown(kept);
  return kept.length === turns.length;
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

/** Lets chats go on by themselves in this window, and shows the turns that ran without one. */
export function followChatsThatGoOn(owner: Owner): () => void {
  const { account } = owner;
  const closing = new AbortController();
  const { signal } = closing;
  /** The chats that go on now, and whether something new came for them meanwhile. */
  const going = new Map<string, boolean>();
  let showing: Promise<unknown> = Promise.resolve();
  let timer: ReturnType<typeof setTimeout> | undefined;

  const next = async (hostSession: string) => {
    if (going.has(hostSession)) {
      going.set(hostSession, true);
      return;
    }
    do {
      going.set(hostSession, false);
      await goOn(owner, hostSession, signal).catch((error: unknown) =>
        console.warn("A chat could not go on by itself.", error),
      );
    } while (going.get(hostSession) && !signal.aborted);
    going.delete(hostSession);
  };
  const show = () => {
    clearTimeout(timer);
    showing = showing
      .then(() => (signal.aborted ? true : showOwnTurns(owner)))
      .catch((error: unknown) =>
        console.warn("Turns that ran without a window could not be shown.", error),
      )
      .then((all) => {
        if (all !== false || signal.aborted) return;
        clearTimeout(timer);
        timer = setTimeout(show, lookAgainMs);
      });
  };
  const lookEverywhere = async () => {
    await chatsKnown(signal);
    if (signal.aborted) return;
    show();
    const since = Date.now() - waitsAtMostMs;
    for (const chat of chatsOf(account)) {
      if (chat.archived || chat.lastActivityAt < since) continue;
      void next(await hostSessionOf(account, chat));
    }
  };

  const stop = chatTurns.follow(
    (notice) => {
      if (notice.type === "chat_waiting")
        // A turn that another window started has to end first too.
        void settleOpenTurns(account).then(
          () => next(notice.session_id),
          () => undefined,
        );
      else if (notice.type === "chat_turn") show();
      else if (notice.type === "wake_ended") notify({ message: notice.message });
    },
    () => void lookEverywhere(),
  );
  void lookEverywhere();
  return () => {
    closing.abort();
    clearTimeout(timer);
    stop();
  };
}
