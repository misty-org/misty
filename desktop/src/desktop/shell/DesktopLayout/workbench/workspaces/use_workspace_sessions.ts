import { hasTauriInternals } from "@/shared/platform/tauri";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { notify, type ResourceSession } from "@misty/ui";
import { stopRunFamily } from "@misty/work/runs/owner_runs";
import { apiRequest } from "@/api/client/request";
import {
  aiSurfaceAPI,
  readResourceSessions,
  controlResourceSession,
  useTerminalLive,
  TERMINAL_CLOSED_EVENT,
} from "@/features/agents";
import { useSessionRegistry, type AgentSession } from "@/features/sessions";
import { placeOfRun, stopElsewhere } from "./elsewhere/run_elsewhere";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";
import {
  forgetSession,
  isTerminalFreeChat,
  onSessionsChanged,
  sessionIds,
  sessionsChanged,
} from "./workspace_sessions";

// A browser tab can render a restored workspace without a native bridge.
// Focus and manual refresh still work when the webview listener is unavailable.
export function listenWorkspaceSessionExits(refresh: (id: string) => void) {
  if (!hasTauriInternals()) return;
  try {
    const closed = getCurrentWebview()
      .listen<{ id: string }>(TERMINAL_CLOSED_EVENT, ({ payload }) => {
        const id = payload?.id;
        if (typeof id === "string" && id.startsWith("mode-terminal-")) refresh(id);
      })
      .catch(() => undefined);
    return () => {
      void closed.then((stop) => stop?.());
    };
  } catch {
    return;
  }
}

const states = { needs_you: "blocked", working: "working", idle: "idle" } as const;

const chatRow = (chat: AgentSession): ResourceSession => ({
  id: chat.sessionId,
  folder: "",
  workspace: chat.workspaceId,
  label: chat.agentName,
  agent: chat.provider,
  state: states[chat.status],
  binding: "bound",
  lastActivityAt: chat.lastActivityAt,
});

export function useWorkspaceSessions(scope: string, key: string) {
  const [inventory, setInventory] = useState<ResourceSession[]>([]);
  const [chats, setChats] = useState<string[]>([]);
  const registry = useSessionRegistry((state) => (chats.length ? state.sessionsById : undefined));
  const [error, setError] = useState(false);
  const owner = useRef<string | undefined>(undefined);
  const pendingRead = useRef(0);
  const live = useTerminalLive((state) => state.byId);
  useLayoutEffect(() => {
    owner.current = key;
    return () => {
      owner.current = undefined;
    };
  }, [key]);
  const refresh = useCallback(async () => {
    const read = ++pendingRead.current;
    const all = hasTauriInternals() && scope ? sessionIds(key) : [];
    const ids = new Set(all.filter((id) => !isTerminalFreeChat(id)));
    if (owner.current === key) setChats(all.filter(isTerminalFreeChat));
    try {
      const list = ids.size ? await readResourceSessions(scope) : [];
      if (owner.current !== key || read !== pendingRead.current) return;
      setInventory(list.filter((s) => ids.has(s.id)));
      setError(false);
    } catch {
      if (owner.current === key && read === pendingRead.current) {
        setError(true);
        setInventory([]);
      }
    }
  }, [scope, key]);
  useEffect(() => onSessionsChanged(new Set([key]), () => void refresh()), [key, refresh]);
  useEffect(() => {
    void refresh();
    window.addEventListener("focus", refresh);
    const stopListening = listenWorkspaceSessionExits((id) => {
      if (sessionIds(key).includes(id)) void refresh();
    });
    return () => {
      window.removeEventListener("focus", refresh);
      stopListening?.();
    };
  }, [refresh, key]);

  const withoutTerminal = chats.flatMap((id) => {
    const chat = registry?.[id];
    return chat && !chat.archived ? [chatRow(chat)] : [];
  });
  const terminals = inventory.map((row) => {
    const state = live[row.id];
    return state
      ? { ...row, agent: state.agent, state: state.state, label: state.customLabel || row.label }
      : row;
  });
  const sessions = withoutTerminal.length ? [...withoutTerminal, ...terminals] : terminals;
  async function stop(session: ResourceSession) {
    await stopWorkspaceSession(scope, key, session, () => owner.current === key);
  }
  return { sessions, error, refresh, stop };
}
export async function copySessionId(session: ResourceSession) {
  try {
    await navigator.clipboard.writeText(session.id);
    notify({ message: "Copied session ID." });
  } catch {
    notify({ tone: "error", message: "Couldn’t copy this session ID." });
  }
}

export async function stopWorkspaceSession(
  scope: string,
  key: string,
  session: ResourceSession,
  mounted: () => boolean,
) {
  const current = () => mounted() && sessionIds(key).includes(session.id);
  if (!current()) throw new Error("This session is no longer attached to this workspace.");
  if (isTerminalFreeChat(session.id)) {
    const chat = useWorkspaceStructuredSessionStore.getState().sessions[session.id];
    const run = chat?.activeRunId;
    if (run) void stopRunFamily(apiRequest, run).catch(() => undefined);
    // The turn stops where it runs: on the other computer, or on this one's engine.
    if (run && placeOfRun(run)) await stopElsewhere(run);
    else if (run) await aiSurfaceAPI.cancelInvocation(run).catch(() => undefined);
    return forgetSession(key, session.id);
  }
  // controlResourceSession rechecks the host inventory and process state after confirmation.
  try {
    await controlResourceSession(scope, session, "end", current);
  } catch (cause) {
    if (current()) sessionsChanged(key);
    throw cause;
  }
  if (!current()) throw new Error("The active workspace changed.");
  forgetSession(key, session.id);
}
