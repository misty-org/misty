import type { WorkspaceTools } from "@/features/agents";
import { WorkspaceTerminal } from "./WorkspaceTerminal";
import {
  expectWorkspaceShell,
  selectWorkspaceShell,
  type useWorkspaceShells,
} from "./workspace_terminals";

/** The Toolkit's Terminal: the workspace's own shells. */
export function workspaceTerminalTool({
  scope,
  workspaceId,
  shells,
  waiting,
  onStart,
  onGone,
  onClose,
  onAgain,
}: {
  scope: string;
  workspaceId: string;
  shells: ReturnType<typeof useWorkspaceShells>;
  waiting: boolean;
  onStart(): Promise<boolean>;
  onGone(id: string): void;
  onClose(id: string): void;
  onAgain(): void;
}): NonNullable<WorkspaceTools["terminal"]> {
  return {
    render: () => (
      <WorkspaceTerminal
        scope={scope}
        shell={shells.active}
        waiting={waiting}
        onStart={(asked) => {
          if (asked) expectWorkspaceShell(scope, workspaceId);
          return onStart();
        }}
        onGone={onGone}
      />
    ),
    tabs: {
      items: shells.items.map((shell, index) => ({
        id: shell.id,
        label: shell.title === "Terminal" && index ? `Terminal ${index + 1}` : shell.title,
      })),
      active: shells.active?.id,
      select: (id) => selectWorkspaceShell(scope, workspaceId, id),
      close: onClose,
    },
    again: () => {
      expectWorkspaceShell(scope, workspaceId);
      onAgain();
    },
  };
}
