import { useMemo } from "react";
import type { ResourceSession } from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isScopedTerminalId } from "@/desktop/shell/DesktopLayout/workbench/workspaces/RetainedTerminals";
import { isWorkspaceAgentSession } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_sessions";
import { workspaceTerminalTool } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceTerminalTool";
import type { WorkspaceSession } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";
import type { useWorkspaceShells } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_terminals";
import type { useEditorTerminals } from "./use_editor_terminals";

/** Work's terminal, drawn in the Editor's Terminal block. */
export function useEditorTerminalTool({
  scope,
  workspaceId,
  folder,
  linked,
  dock,
  shells,
  live,
  terminals,
  waiting,
  onCloseAgent,
}: {
  scope: string;
  workspaceId: string;
  folder: string | undefined;
  /** The folder answered, so a new shell starts in it. */
  linked: boolean;
  dock: HTMLElement;
  shells: ReturnType<typeof useWorkspaceShells>;
  live: WorkspaceSession | undefined;
  terminals: ReturnType<typeof useEditorTerminals>;
  waiting: boolean;
  onCloseAgent(): void;
}) {
  return useMemo(
    () =>
      hasTauriInternals()
        ? workspaceTerminalTool({
            scope,
            workspaceId,
            folder,
            dock,
            shells,
            agent: live,
            selectedAgent: terminals.selectedAgentTerminal,
            selectAgent: terminals.selectAgentTerminal,
            waiting,
            onStart: terminals.startShell,
            onGone: terminals.closeShell,
            onClose: terminals.setKilling,
            onAgain: () => void terminals.launch(linked ? "project" : "scratch"),
            onCloseAgent,
          })
        : undefined,
    [scope, workspaceId, folder, dock, shells, live, terminals, waiting, linked, onCloseAgent],
  );
}

/** Every agent terminal that stays running while its block is hidden, each once. */
export function agentTerminalIds(
  sessions: readonly ResourceSession[],
  live: WorkspaceSession | undefined,
) {
  const ids = sessions.filter(isWorkspaceAgentSession).map((item) => item.id);
  if (live?.kind === "agent" && isScopedTerminalId(live.target)) ids.push(live.target);
  return [...new Set(ids)];
}
