import { hasChat } from "@misty/work/engines/engine_names";
import { useSidePanel, type WorkspaceTools } from "@/features/agents";
import { parsePairedTarget } from "./execution_host_terminal";
import { DockSlot, isScopedTerminalId } from "./RetainedTerminals";
import { WorkspaceTerminal } from "./WorkspaceTerminal";
import { leaveWorkspaceSession, type WorkspaceSession } from "./workspace_session_view";
import {
  expectWorkspaceShell,
  selectWorkspaceShell,
  type useWorkspaceShells,
} from "./workspace_terminals";

/** The Toolkit's Terminal: the open agent's own terminal, then the workspace's shells. */
export function workspaceTerminalTool({
  scope,
  workspaceId,
  folder,
  dock,
  shells,
  agent,
  selectedAgent,
  selectAgent,
  waiting,
  onStart,
  onGone,
  onClose,
  onAgain,
  onCloseAgent = () => useSidePanel.getState().close("terminal"),
}: {
  scope: string;
  workspaceId: string;
  folder: string | undefined;
  dock: HTMLElement;
  shells: ReturnType<typeof useWorkspaceShells>;
  agent: WorkspaceSession | undefined;
  /** The terminal tab the person picked last, if any. */
  selectedAgent: string | undefined;
  selectAgent(id: string | undefined): void;
  waiting: boolean;
  onStart(): Promise<boolean>;
  onGone(id: string): void;
  onClose(id: string): void;
  onAgain(): void;
  /** Closes the terminal while the agent in it keeps running. */
  onCloseAgent?(): void;
}): NonNullable<WorkspaceTools["terminal"]> {
  // The Toolkit is the only visible host for a retained agent PTY.
  // Structured sessions (sess_*) do not own a PTY, so Terminal falls back to the workspace shell.
  const agentHasPty =
    agent?.kind === "agent" &&
    (Boolean(parsePairedTarget(agent.target)) || isScopedTerminalId(agent.target));
  const retained =
    agent?.kind === "agent" && !parsePairedTarget(agent.target) && isScopedTerminalId(agent.target);
  // An agent that works only in its terminal shows it first, until a shell is picked.
  const agentFirst =
    selectedAgent === undefined && Boolean(agent?.provider && !hasChat(agent.provider));
  const showingAgent =
    agentHasPty && (selectedAgent === agent.target || agentFirst || !shells.active);
  return {
    render: () =>
      showingAgent && retained ? (
        <DockSlot dock={dock} />
      ) : (
        <WorkspaceTerminal
          scope={scope}
          shell={
            showingAgent
              ? {
                  id: agent.target,
                  title: agent.title,
                  folder: folder ?? "",
                }
              : shells.active
          }
          waiting={waiting}
          onStart={(asked) => {
            if (asked) expectWorkspaceShell(scope, workspaceId);
            return onStart();
          }}
          onGone={showingAgent ? () => leaveWorkspaceSession(scope, workspaceId) : onGone}
        />
      ),
    tabs: {
      items: [
        ...(agent && agentHasPty ? [{ id: agent.target, label: agent.title }] : []),
        ...shells.items.map((shell, index) => ({
          id: shell.id,
          label: shell.title === "Terminal" && index ? `Terminal ${index + 1}` : shell.title,
        })),
      ],
      active: showingAgent ? agent.target : shells.active?.id,
      select: (id) => {
        selectAgent(id);
        if (id !== agent?.target) selectWorkspaceShell(scope, workspaceId, id);
      },
      close: (id) => {
        if (id === agent?.target) onCloseAgent();
        else onClose(id);
      },
    },
    again: () => {
      expectWorkspaceShell(scope, workspaceId);
      onAgain();
    },
  };
}
