import { threadSettings } from "@features/agents";
import { useCollaborationStore, useComposerChoices } from "@features/agents/composerControls";
import { threads } from "@features/agents/transcript";
import { useSessionRegistry } from "@features/agents/sessions";
import { isBuddyWorkspace } from "@features/agents/page-agents/pageWorkspace";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { nativeSessionId } from "./runPrompt";
import { runnable, sessionOf, type Owner } from "./runnableSessions";

/** Long enough for a mode and the plan switch that goes with it. */
const SETTLED_MS = 300;

async function send(owner: Owner, id: string) {
  const session = await runnable(owner, id);
  if (parseRemoteFolder(session.folder)) return;
  const thread = await nativeSessionId(session);
  const request = await threadSettings({
    session: thread,
    conversationId: thread,
    buddyChat: isBuddyWorkspace(session.workspaceId) || undefined,
    workspaceFolder: session.folder || undefined,
    spaceId: session.spaceId,
    agent: { id: session.agentId, engine: session.engine },
  });
  await threads.settings(thread, request);
}

/** The IDs whose entry changed. One that was only read from disk now didn't change. */
const changed = <T>(now: Record<string, T>, before: Record<string, T>) =>
  Object.keys(now).filter((id) => before[id] && now[id] !== before[id]);

/**
 * An agent that goes on by itself uses the thread's settings. A mode, model or effort picked meanwhile counts for that
 * too, not only from the next message.
 */
export function followSettings(owner: Owner): () => void {
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  const soon = (id: string) => {
    const known = useSessionRegistry.getState().sessionsById[id];
    if (!known || !sessionOf(id)?.runs.length) return;
    clearTimeout(timers.get(id));
    timers.set(
      id,
      setTimeout(() => {
        timers.delete(id);
        void send(owner, id).catch((error: unknown) =>
          console.warn("A thread's settings could not be passed on.", error),
        );
      }, SETTLED_MS),
    );
  };
  const stops = [
    useComposerChoices.subscribe((now, before) =>
      changed(now.byConversation, before.byConversation).forEach(soon),
    ),
    useCollaborationStore.subscribe((now, before) =>
      changed(now.byConversation, before.byConversation).forEach(soon),
    ),
  ];
  return () => {
    for (const stop of stops) stop();
    for (const timer of timers.values()) clearTimeout(timer);
  };
}
