import { useEffect, useMemo, useRef, useState } from "react";
import { SquareTerminal } from "lucide-react";
import { EmptyState, PaneLoading } from "@misty-ui/desktop";
import { TerminalView } from "@/features/agents/workScreens";
import { createExecutionPeerConnector, parsePairedTarget } from "./executionHostTerminal";
import { forgetExpectedShell, isExpectedShell, type WorkspaceShell } from "./workspaceTerminals";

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
  /** `asked` when the person pressed for it, rather than the page opening one. */
  onStart(asked: boolean): Promise<boolean>;
  onGone(id: string): void;
}) {
  const asked = useRef(false);
  const [failed, setFailed] = useState(false);
  const start = async (asked = false) => {
    setFailed(false);
    setFailed(!(await onStart(asked)));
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
        action={{ label: "New terminal", onClick: () => void start(true) }}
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
  const [asked] = useState(() => isExpectedShell(shell.id));
  useEffect(() => forgetExpectedShell(shell.id), [shell.id]);
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <TerminalView
        id={paired?.id ?? shell.id}
        cwd={paired?.folder ?? shell.folder}
        modeScope={scope}
        attachOnly
        focused={asked}
        connectPeer={peer?.connectPeer}
        onCloseTab={leave}
        onGone={leave}
      />
    </div>
  );
}
