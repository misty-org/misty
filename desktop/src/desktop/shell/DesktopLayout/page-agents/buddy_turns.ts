import type { StructuredRunDescriptor } from "@misty/work/bots/structured_transcript";
import { conversationTitle } from "@misty/work/conversation/turns_conversation";
import { engineName } from "@misty/work/engines/engine_names";
import { defaultEngineId } from "@/features/agents";
import { buddyControls, type BuddySnapshot, type BuddyTurn } from "@/features/buddy/buddy_controls";
import { followBuddy } from "@/features/buddy/buddy_state";
import { useSessionRegistry } from "@/features/sessions";
import { useSettingsStore } from "@/features/settings";
import {
  chatsKnown,
  idle,
  sendTyped,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/chats_go_on";
import { registerNewChat } from "@/desktop/shell/DesktopLayout/build-page/workspaces/new_chat";
import {
  detailsOf,
  runnable,
  sessionOf,
  type Owner,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/runnable_sessions";
import {
  keepOwnTurn,
  loadSavedTurns,
  settleOpenTurns,
  trackConversation,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/session_saving";
import { buddyWorkspaceId } from "./page_workspace";

const noChat = (account: string) => ({ account, id: "", engine: "" });

/** Puts something asked on screen into its chat, and follows its answer there. */
async function keepTurn(owner: Owner, { runId, prompt, startedAtMs, chat }: BuddyTurn) {
  const { account } = owner;
  const { id, engine } = chat;
  const workspaceId = buddyWorkspaceId(account);
  const run: StructuredRunDescriptor = {
    id: runId,
    owner_user_id: account,
    actor_kind: "human",
    session_id: id,
    workspace_id: workspaceId,
    prompt,
    created_at: new Date(startedAtMs).toISOString(),
  };
  if (!useSessionRegistry.getState().sessionsById[id])
    registerNewChat({
      account,
      sessionId: id,
      workspaceId,
      workspaceName: "Buddy",
      agentName: conversationTitle(undefined, engineName(engine), [
        { run, events: [], nextSeq: 1, status: "running" },
      ]),
      engine,
      working: true,
    });
  const details = detailsOf(await runnable(owner, id));
  await loadSavedTurns(account, id);
  trackConversation(account, details);
  if (!(await keepOwnTurn(account, details, run))) await settleOpenTurns(account);
}

/**
 * Makes the Buddy on screen and the one in the panel the same: what is asked on screen goes into the chat the panel
 * shows, and both use one agent. Only one window at a time does this.
 */
export function joinBuddy(owner: Owner): () => void {
  const { account } = owner;
  const closing = new AbortController();
  const { signal } = closing;
  const taken = new Set<string>();
  let shown: BuddySnapshot | undefined;
  let keeping: Promise<unknown> = Promise.resolve();
  let usual = "";

  const keep = async (turn: BuddyTurn) => {
    await chatsKnown(signal);
    if (signal.aborted) return;
    await keepTurn(owner, turn);
    await buddyControls.setConfig({ keptTurns: [turn.runId] });
    // What was typed in the panel meanwhile goes next, unless something else was asked on screen first.
    void idle(turn.chat.id, signal)
      .then(() => {
        if (signal.aborted || sessionOf(turn.chat.id)?.runs.at(-1)?.run.id !== turn.runId) return;
        return sendTyped(owner, turn.chat.id);
      })
      .catch((error: unknown) => console.warn("A typed message has to wait.", error));
  };

  const stopFollowing = followBuddy((state) => {
    // Each account has its own chats with Buddy. Asked once, so two accounts' windows never take turns at it.
    if (!shown && state.chat.account !== account)
      void buddyControls.setConfig({ chat: noChat(account) }).catch(() => undefined);
    shown = state;
    for (const turn of state.turns) {
      if (turn.chat.account !== account || taken.has(turn.runId)) continue;
      taken.add(turn.runId);
      keeping = keeping
        .then(() => keep(turn))
        .catch((error: unknown) => console.warn("Buddy's turn could not be kept.", error));
    }
  });

  // An archived or deleted chat isn't the one Buddy goes on with.
  const stopWatching = useSessionRegistry.subscribe((now, before) => {
    const id = shown?.chat.id;
    if (!id || !before.sessionsById[id] || before.sessionsById[id].archived) return;
    if (now.sessionsById[id] && !now.sessionsById[id].archived) return;
    void buddyControls.setConfig({ chat: noChat(account) }).catch(() => undefined);
  });

  const tellUsual = async () => {
    const engine = await defaultEngineId().catch(() => "");
    if (!engine || engine === usual || signal.aborted) return;
    usual = engine;
    await buddyControls.setConfig({ usualEngineId: engine }).catch(() => undefined);
  };
  void tellUsual();
  const stopSettings = useSettingsStore.subscribe(() => void tellUsual());

  return () => {
    closing.abort();
    stopFollowing();
    stopWatching();
    stopSettings();
  };
}
