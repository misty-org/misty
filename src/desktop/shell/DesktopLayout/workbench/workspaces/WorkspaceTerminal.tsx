import { useEffect, useMemo, useRef, useState } from "react";
import { SquareTerminal } from "lucide-react";
import { EmptyState, PaneLoading } from "@misty/ui";
import { TerminalView } from "@/features/agents";
import { createExecutionPeerConnector, parsePairedTarget } from "./execution_host_terminal";
import type { WorkspaceShell } from "./workspace_terminals";

/** The workspace's open terminal. With none open, it brings one back or starts one. */
export function WorkspaceTerminal({
  scope,
  shell,
  waiting,
  onStart,
  onGone,
}: {
  scope: string;
  shell?: WorkspaceShell;
  /** Its folder is still being checked. */
  waiting: boolean;
  onStart(): Promise<boolean>;
  onGone(id: string): void;
}) {
  const asked = useRef(false);
  const [failed, setFailed] = useState(false);
  const start = async () => {
    setFailed(false);
    setFailed(!(await onStart()));
  };
  useEffect(() => {
    if (shell || waiting || asked.current) return;
    asked.current = true;
    void start();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- starts once, when there is none to show
  }, [shell, waiting]);
  if (shell) return <Shell key={shell.id} scope={scope} shell={shell} onGone={onGone} />;
  if (failed)
    return (
      <EmptyState
        icon={SquareTerminal}
        title="No terminal is open"
        action={{ label: "New terminal", onClick: () => void start() }}
      />
    );
  return <PaneLoading label="Opening a terminal" />;
}

function Shell({
  scope,
  shell,
  onGone,
}: {
  scope: string;
  shell: WorkspaceShell;
  onGone(id: string): void;
}) {
  const peer = useMemo(() => createExecutionPeerConnector(scope, shell.id), [scope, shell.id]);
  const paired = parsePairedTarget(shell.id);
  const leave = () => onGone(shell.id);
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <TerminalView
        id={paired?.id ?? shell.id}
        cwd={paired?.folder ?? shell.folder}
        modeScope={scope}
        attachOnly
        connectPeer={peer?.connectPeer}
        pairedHerdr={peer?.pairedHerdr}
        onCloseTab={leave}
        onGone={leave}
      />
    </div>
  );
}
