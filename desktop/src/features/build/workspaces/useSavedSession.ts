import { useCallback, useEffect, useRef, useState } from "react";
import { conversationTitle } from "@misty/agent-kit/conversation/turnsConversation";
import { useSessionRegistry } from "@features/agents/sessions";
import {
  followServerTurns,
  loadSavedTurns,
  loadServerTurns,
  trackConversation,
} from "./sessionSaving";
import { useWorkspaceStructuredSessionStore } from "./workspaceStructuredSessionStore";

/** The sidebar names a conversation after its first request, until it is given a name. */
function nameConversation(id: string, agentLabel: string, title: string) {
  const registry = useSessionRegistry.getState();
  const session = registry.sessionsById?.[id];
  if (session && title !== agentLabel && session.agentName !== title)
    registry.upsertSession({ ...session, agentName: title });
}

/** This computer runs the conversation, another one does, or it lives only in its terminal. */
export type SavedIn = "here" | "server" | "nowhere";

/** Brings back a conversation's earlier turns, and saves what is added to it. */
export function useSavedSession({
  account,
  conversationId,
  workspaceId,
  folder,
  engine,
  agentLabel,
  name,
  savedIn,
}: {
  account: string;
  conversationId: string;
  workspaceId: string;
  folder?: string;
  engine: string;
  agentLabel: string;
  name?: string;
  savedIn: SavedIn;
}) {
  const [loading, setLoading] = useState(true);
  const [problem, setProblem] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const loaded = useRef<Promise<void>>(Promise.resolve());
  const first = useWorkspaceStructuredSessionStore(
    (state) => state.sessions[conversationId]?.runs[0],
  );

  useEffect(() => {
    let current = true;
    setLoading(true);
    setProblem(false);
    const done = (failed: boolean) => {
      if (!current) return;
      setLoading(false);
      setProblem(failed);
    };
    if (savedIn === "nowhere") return done(false);
    if (savedIn === "server") {
      const stop = followServerTurns(account, conversationId, done);
      return () => {
        current = false;
        stop();
      };
    }
    loaded.current = loadSavedTurns(account, conversationId).then(
      () => done(false),
      () => done(true),
    );
    return () => {
      current = false;
    };
  }, [account, attempt, conversationId, savedIn]);

  const title = conversationTitle(name, agentLabel, first ? [first] : []);
  useEffect(() => {
    if (savedIn !== "here") return;
    nameConversation(conversationId, agentLabel, title);
    trackConversation(account, {
      id: conversationId,
      workspaceId,
      engineId: engine,
      title,
      folder,
    });
  }, [account, agentLabel, conversationId, engine, folder, savedIn, title, workspaceId]);

  const ready = useCallback(() => loaded.current, []);
  const loadOlder = useCallback(async () => {
    const before =
      useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.runs[0]?.run.id;
    if (!before) return;
    if (savedIn === "server") await loadServerTurns(conversationId, before);
    else await loadSavedTurns(account, conversationId, before);
  }, [account, conversationId, savedIn]);
  const reload = useCallback(() => setAttempt((count) => count + 1), []);

  return { loading, problem, ready, reload, loadOlder };
}
