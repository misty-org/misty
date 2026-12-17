import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { WorkspaceAgentPicker } from "@misty/ui";
import {
  openWorkspaceAgent,
  useEnginesList,
  type TerminalAgentId,
  type InstalledTerminalAgent,
} from "@/features/agents";
import { setBrowserWebviewsSuspended } from "@/features/app-windows";
import { availableTerminalAgents, workspaceAgents } from "./workspace_agent_catalog";
import { failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { readWorkspaceFolder } from "./workspace_folder";
import { rememberSession, sessionKey } from "./workspace_sessions";

interface Props {
  account: string;
  scope: string;
  workspaceId: string;
  folder: string;
  onCancel(): void;
  onManage(): void;
  onStarted(): void;
}
export function WorkspaceAgentLaunch(props: Props) {
  return (
    <ScopedAgentLaunch
      key={JSON.stringify([props.scope, props.account, props.workspaceId, props.folder])}
      {...props}
    />
  );
}
function ScopedAgentLaunch({
  account,
  scope,
  workspaceId,
  folder,
  onCancel,
  onManage,
  onStarted,
}: Props) {
  const engines = useEnginesList();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const active = useRef(false);
  const pending = useRef(false);
  useLayoutEffect(() => {
    active.current = true;
    setBrowserWebviewsSuspended(true, "workbench-start-agent");
    return () => {
      active.current = false;
      setBrowserWebviewsSuspended(false, "workbench-start-agent");
    };
  }, []);
  const [extra, setExtra] = useState<InstalledTerminalAgent[]>();
  useEffect(() => {
    if (!folder || !account || !scope) return;
    let live = true;
    void Promise.resolve().then(async () => {
      if (!live) return;
      const rows = await availableTerminalAgents(scope);
      if (live) setExtra(rows);
    });
    return () => {
      live = false;
    };
  }, [scope, folder, account]);
  const agents = workspaceAgents(engines.data, extra ?? []);

  async function start(engine: TerminalAgentId) {
    if (
      !active.current ||
      pending.current ||
      !agents.some((item) => item.installed && !item.unavailable && item.id === engine)
    )
      return;
    setError(undefined);
    pending.current = true;
    setBusy(true);
    const current = () => active.current;
    try {
      const live = await readWorkspaceFolder(account, folder);
      if (!current()) return;
      const id = await openWorkspaceAgent(scope, live.path, engine, current);
      if (!id) return;
      rememberSession(sessionKey(scope, workspaceId), id);
      if (current()) onStarted();
    } catch (cause) {
      if (current()) setError(failureText(cause));
    } finally {
      pending.current = false;
      if (current()) setBusy(false);
    }
  }

  return (
    <WorkspaceAgentPicker
      agents={agents}
      folder={folder}
      loading={engines.loading && !engines.data && !extra?.length}
      discovering={!!scope && !!folder && !!account && !extra}
      busy={busy}
      error={
        error ??
        (engines.error && !engines.data ? "Couldn’t check the standard agents." : undefined)
      }
      onStart={(engine) => void start(engine)}
      onCancel={onCancel}
      onManage={() => {
        onCancel();
        onManage();
      }}
    />
  );
}
