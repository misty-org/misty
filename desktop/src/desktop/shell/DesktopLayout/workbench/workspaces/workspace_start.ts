import { useLayoutEffect, useRef, useState } from "react";
import { showWorkspaceSession } from "./workspace_session_view";
import { notify } from "@misty/ui";
import {
  listEngines,
  type InstalledTerminalAgent,
  type TerminalAgentId,
  openWorkspaceAgent,
} from "@/features/agents";
import { terminalAgentName } from "@/features/agents/engine_catalog";
import { hasChat } from "@misty/work/engines/engine_names";
import { activeLayoutView, useWorkspaceStore } from "@/features/app-windows";
import { availableTerminalAgents, workspaceAgents } from "./workspace_agent_catalog";
import { failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { getWorkspaceCatalog, workspaceRouteId, updateLocalWorkspace } from "./catalog";
import { rememberSession, sessionKey } from "./workspace_sessions";
import { showAgentTerminal } from "./agent_terminal";
import { rememberTerminalTab } from "./agent_terminal_tabs";
import { registerNewChat } from "./new_chat";
import { useFileTarget } from "./files/workspace_file_target";

export type WorkspaceStart = "workspace" | "files" | TerminalAgentId;
export function useWorkspaceStart(scope: string, folder: string | undefined) {
  const owner = JSON.stringify([scope, folder]);
  const [choice, setChoice] = useState<{ owner: string; value: WorkspaceStart }>();
  const [inventory, setInventory] = useState<{
    owner: string;
    engines?: Awaited<ReturnType<typeof listEngines>>;
    extras: InstalledTerminalAgent[];
    error?: string;
    loading?: boolean;
  }>();
  const generation = useRef(0);
  const pending = useRef(false);
  useLayoutEffect(() => {
    pending.current = false;
    setInventory(undefined);
    setChoice(undefined);
    const cancel = () => {
      generation.current += 1;
    };
    return cancel;
  }, [owner]);
  const current = inventory?.owner === owner ? inventory : undefined;
  const agents = workspaceAgents(current?.engines, current?.extras ?? []);
  const value = choice?.owner === owner ? choice.value : "workspace";
  return {
    start: {
      value,
      linked: !!folder,
      agents,
      loading: !!current?.loading,
      error: current?.error,
      onOpen() {
        if (!folder || !scope || pending.current || current?.engines) return;
        pending.current = true;
        const id = ++generation.current;
        setInventory({ owner, extras: current?.extras ?? [], loading: true });
        // Only opening After creation on a verified folder may discover CLIs.
        void Promise.allSettled([listEngines(), availableTerminalAgents(scope)]).then(
          ([standard, extras]) => {
            if (generation.current !== id) return;
            pending.current = false;
            setInventory({
              owner,
              engines: standard.status === "fulfilled" ? standard.value : undefined,
              extras: extras.status === "fulfilled" ? extras.value : [],
              error:
                standard.status === "rejected"
                  ? "Couldn’t find installed CLIs. Open the menu again to retry."
                  : undefined,
            });
          },
        );
      },
      onChange(next: string) {
        if (next === "workspace" || (next === "files" && folder)) setChoice({ value: next, owner });
        else {
          const found = agents.find(
            (agent) => agent.id === next && agent.installed && !agent.unavailable,
          );
          if (found && folder) setChoice({ value: found.id, owner });
        }
      },
    },
    reset: () => setChoice(undefined),
  };
}

// Wait only for the newly selected workspace's own file source. No pending
// launch state goes into history, storage, route parameters or a tab's state.
function openFiles(scope: string, id: string, folder: string, current: () => boolean) {
  const stop = () => {
    unsubscribe();
    window.clearTimeout(timer);
  };
  const open = () => {
    if (!current()) return stop();
    const source = useFileTarget.getState().source;
    if (!source || source.id !== id || source.scope !== scope || source.root !== folder) return;
    stop();
    source.open();
  };
  const unsubscribe = useFileTarget.subscribe(open);
  const timer = window.setTimeout(stop, 15000);
  open();
}

export async function startCreatedWorkspace(
  scope: string,
  id: string,
  folder: string | undefined,
  destination: WorkspaceStart,
  mounted: () => boolean,
  errorPrefix = "Workspace created. ",
) {
  const current = () =>
    mounted() &&
    workspaceRouteId(activeLayoutView(useWorkspaceStore.getState().layout)?.route) === id;
  if (destination === "workspace" || !current()) return;
  if (destination === "files") {
    if (folder) openFiles(scope, id, folder, current);
    return;
  }
  try {
    if (!folder) return;
    const inTerminal = !hasChat(destination);
    const name = terminalAgentName(destination) ?? destination;
    // A chat has no terminal. Only an agent that works in its own CLI gets one started.
    const session = inTerminal
      ? await openWorkspaceAgent(scope, folder, destination, current)
      : registerNewChat({
          workspaceId: id,
          workspaceName: getWorkspaceCatalog(scope).items.find((entry) => entry.id === id)?.name,
          agentName: name,
          engine: destination,
        });
    if (!session) return;
    rememberSession(sessionKey(scope, id), session);
    updateLocalWorkspace(scope, id, { lastActivityAt: Date.now() });
    if (!current()) return;
    if (inTerminal) rememberTerminalTab(session);
    showWorkspaceSession(scope, id, {
      kind: "agent",
      target: session,
      provider: destination,
      title: name,
      mode: inTerminal ? "terminal" : "chat",
    });
    if (inTerminal) showAgentTerminal();
  } catch (cause) {
    if (current()) notify({ tone: "error", message: errorPrefix + failureText(cause) });
  }
}
