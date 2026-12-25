import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { notify, type ResourceSession } from "@misty/ui";
import {
  controlResourceSession,
  modeTerminalFolder,
  openLinkedTerminal,
  openScratchTerminal,
  readResourceSessions,
  terminalAPI,
} from "@/features/agents";
import { updateLocalWorkspace } from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import {
  closeExecutionHostTerminal,
  isSshBridgeTarget,
  openExecutionHostTerminal,
  parsePairedTarget,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/execution_host_terminal";
import { showWorkspaceSession } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";
import {
  isWorkspaceAgentSession,
  rememberSession,
  sessionIds,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_sessions";
import {
  dropWorkspaceShell,
  readWorkspaceShells,
  showWorkspaceShell,
  type useWorkspaceShells,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_terminals";
import { readWorkspaceFolder } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_folder";

export function useEditorTerminals({
  scope,
  workspaceId,
  account,
  key,
  checkout,
  bound,
  verifiedFolder,
  executionHost,
  shells,
  refreshSessions,
  showTerminalBlock,
  closeTerminalBlock,
}: {
  scope: string;
  workspaceId: string;
  account: string;
  key: string;
  checkout: string | undefined;
  bound: string | undefined;
  verifiedFolder: boolean;
  executionHost: string;
  shells: ReturnType<typeof useWorkspaceShells>;
  refreshSessions(): Promise<unknown>;
  showTerminalBlock(): void;
  closeTerminalBlock(): void;
}) {
  const [busy, setBusy] = useState(false);
  const [selectedAgentTerminal, selectAgentTerminal] = useState<string>();
  const [killing, setKilling] = useState<string | null>(null);
  const mounted = useRef(false);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const showShell = useCallback(
    (id: string, title: string, fallback = "") => {
      selectAgentTerminal(id);
      showWorkspaceShell(scope, workspaceId, {
        id,
        title,
        folder: modeTerminalFolder(scope, id) ?? fallback,
      });
      showTerminalBlock();
    },
    [scope, showTerminalBlock, workspaceId],
  );

  const closeShell = useCallback(
    (id: string) => {
      if (shells.items.length < 2) closeTerminalBlock();
      dropWorkspaceShell(scope, workspaceId, id);
      if (parsePairedTarget(id) || isSshBridgeTarget(id)) closeExecutionHostTerminal(scope, id);
    },
    [closeTerminalBlock, scope, shells.items.length, workspaceId],
  );

  const killShell = useCallback(
    async (id: string) => {
      if (parsePairedTarget(id) || isSshBridgeTarget(id)) closeExecutionHostTerminal(scope, id);
      else await terminalAPI.close(id).catch(() => undefined);
      closeShell(id);
    },
    [closeShell, scope],
  );

  const launch = useCallback(
    async (action: "scratch" | "project" | ResourceSession) => {
      if (busy) return;
      setBusy(true);
      const current = () => mounted.current;
      try {
        let id: string | undefined;
        // Every terminal of a project on another computer opens there.
        if (action === "scratch" && executionHost === "local")
          id = await openScratchTerminal(scope, current);
        else if (typeof action === "string") {
          if (!checkout || (bound && !verifiedFolder && executionHost === "local")) return;
          const liveFolder = await readWorkspaceFolder(account, checkout);
          if (!current()) return;
          if (executionHost !== "local") {
            const opened = await openExecutionHostTerminal(scope, executionHost, liveFolder.path);
            if (!opened.id || !current()) return;
            showShell(opened.id, opened.title || "Terminal", liveFolder.path);
            return opened.id;
          }
          id = await openLinkedTerminal(scope, checkout, current);
        } else {
          if (isWorkspaceAgentSession(action)) {
            showWorkspaceSession(scope, workspaceId, {
              kind: "agent",
              title: action.label || action.agent || "Agent",
              provider: action.agent || undefined,
              target: action.id,
              mode: "chat",
            });
            return;
          }
          await controlResourceSession(scope, action, "reveal", current);
          id = action.id;
        }
        if (!id || !current()) return;
        rememberSession(key, id);
        const resumed = typeof action === "object" ? action : undefined;
        showShell(id, resumed?.label || "Terminal", resumed?.folder);
        updateLocalWorkspace(scope, workspaceId, { lastActivityAt: Date.now() });
        return id;
      } catch (error) {
        if (current())
          notify({
            tone: "error",
            message:
              error instanceof Error
                ? error.message
                : typeof error === "string"
                  ? error
                  : "Couldn’t open this terminal.",
          });
      } finally {
        if (current()) {
          setBusy(false);
          void refreshSessions();
        }
      }
    },
    [
      account,
      bound,
      busy,
      checkout,
      executionHost,
      key,
      refreshSessions,
      scope,
      showShell,
      verifiedFolder,
      workspaceId,
    ],
  );

  const startShell = useCallback(async () => {
    if ((await readWorkspaceShells(scope, workspaceId)).length) return true;
    const ids = new Set(sessionIds(key));
    const running = ids.size ? await readResourceSessions(scope).catch(() => []) : [];
    if (!mounted.current) return false;
    const last = running.find((item) => ids.has(item.id) && !isWorkspaceAgentSession(item));
    return !!(await launch(
      last ?? (verifiedFolder || executionHost !== "local" ? "project" : "scratch"),
    ));
  }, [executionHost, key, launch, scope, verifiedFolder, workspaceId]);

  return {
    busy,
    selectedAgentTerminal,
    selectAgentTerminal,
    killing,
    setKilling,
    closeShell,
    killShell,
    launch,
    startShell,
  };
}
