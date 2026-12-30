import {
  createElement,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { notify, type WorkspaceEntry } from "@misty/ui";
import {
  modeTerminalFolder,
  openLinkedTerminal,
  openScratchTerminal,
  sidePanelWidened,
  terminalAPI,
  useSidePanel,
} from "@/features/agents";
import { useWorkspaceViewFocused, useWorkspaceViewShown } from "@/features/app-windows";
import type { Space } from "@/features/spaces";
import type { BuildThread } from "./build_threads";
import { MachinePane } from "./machine/MachinePane";
import { SwarmPane } from "./swarm/SwarmPane";
import { useInSwarm } from "./swarm/use_swarms";
import { failureText } from "./worktrees";
import { useFileCommands } from "./workspaces/files/use_file_commands";
import { useWorkspaceFileTarget } from "./workspaces/files/workspace_file_target";
import {
  closeExecutionHostTerminal,
  isSshBridgeTarget,
  openExecutionHostTerminal,
  parsePairedTarget,
  useExecutionHostId,
} from "./workspaces/execution_host_terminal";
import { readWorkspaceFolder, type useVerifiedFolder } from "./workspaces/workspace_folder";
import {
  dropWorkspaceShell,
  readWorkspaceShells,
  showWorkspaceShell,
  useWorkspaceShells,
} from "./workspaces/workspace_terminals";
import { useWorkspacePreview } from "./workspaces/WorkspacePreview";
import { workspaceTerminalTool } from "./workspaces/WorkspaceTerminalTool";
import { workspaceToolset } from "./workspaces/WorkspaceToolset";

export function useBuildThreadTools({
  thread,
  folderName,
  scope,
  account,
  space,
  tabId,
  checkout,
  verified,
  focusComposer,
}: {
  thread: BuildThread;
  folderName: string;
  scope: string;
  account: string;
  space?: Space;
  tabId?: string;
  checkout?: string;
  verified: ReturnType<typeof useVerifiedFolder>;
  focusComposer(): void;
}) {
  const inSwarm = useInSwarm(thread);
  const shown = useWorkspaceViewShown();
  const focused = useWorkspaceViewFocused();
  const widened = useSidePanel(sidePanelWidened);
  const filesOpen = useSidePanel((state) => state.panes.includes("files"));
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const explorer = useWorkspaceFileTarget(
    scope,
    thread.id,
    account,
    verified.folder?.path,
    tabId,
    (action) => {
      if (action === "review") {
        if (!verified.folder?.git) {
          notify({ message: "This folder isn't a Git checkout." });
          return;
        }
        useSidePanel.getState().open("changes");
      } else {
        focusComposer();
      }
    },
  );
  const request = explorer.request;
  useEffect(() => {
    if (!request) return;
    const panel = useSidePanel.getState();
    panel.open("files");
    if (panel.tabs.some((tab) => tab.id === "files")) panel.selectTab("files");
  }, [request]);
  const explorerRef = useRef(explorer);
  useLayoutEffect(() => {
    explorerRef.current = explorer;
  });
  const wasFilesOpen = useRef(filesOpen);
  useEffect(() => {
    const before = wasFilesOpen.current;
    wasFilesOpen.current = filesOpen;
    if (before && !filesOpen && !explorerRef.current.pending) explorerRef.current.close();
  }, [filesOpen]);

  const entryShim = useMemo<WorkspaceEntry>(
    () => ({
      id: thread.id,
      name: folderName,
      status: "in-progress",
      lastActivityAt: thread.updatedAt,
    }),
    [folderName, thread.id, thread.updatedAt],
  );
  const preview = useWorkspacePreview(
    scope,
    thread.id,
    explorer.viewId,
    shown ? verified.folder?.path : undefined,
    () => useSidePanel.getState().open("ports"),
    { account, entries: [entryShim] },
  );
  const [terminalBusy, setTerminalBusy] = useState(false);
  const commandsRef = useFileCommands(
    explorer,
    !!verified.folder?.git,
    !shown || terminalBusy || verified.busy,
    () => useSidePanel.getState().open("simulator"),
  );
  const shells = useWorkspaceShells(scope, thread.id);
  const [killingShellId, setKillingShellId] = useState<string | null>(null);
  const executionHost = useExecutionHostId(scope, verified.folder?.path ?? checkout);

  // Restore host-kept terminals for this checkout after a full app restart.
  useEffect(() => {
    const targetFolder = verified.folder?.path ?? checkout;
    if (!targetFolder || executionHost !== "local") return;
    let active = true;
    void terminalAPI
      .modeTabs(scope)
      .then((kept) => {
        if (!active) return;
        for (const item of kept) {
          if (item.folder === targetFolder) {
            showWorkspaceShell(scope, thread.id, {
              id: item.id,
              title: item.title || "Terminal",
              folder: item.folder,
            });
          }
        }
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [checkout, executionHost, scope, thread.id, verified.folder?.path]);

  const showShell = useCallback(
    (id: string, title: string, fallback = "") => {
      showWorkspaceShell(scope, thread.id, {
        id,
        title,
        folder: modeTerminalFolder(scope, id) ?? fallback,
      });
      useSidePanel.getState().open("terminal");
    },
    [scope, thread.id],
  );

  const closeShell = useCallback(
    (id: string) => {
      if (shells.items.length < 2) useSidePanel.getState().close("terminal");
      dropWorkspaceShell(scope, thread.id, id);
      if (parsePairedTarget(id) || isSshBridgeTarget(id)) closeExecutionHostTerminal(scope, id);
    },
    [scope, shells.items.length, thread.id],
  );

  const killShell = async (id: string) => {
    if (parsePairedTarget(id) || isSshBridgeTarget(id)) closeExecutionHostTerminal(scope, id);
    else await terminalAPI.close(id).catch(() => undefined);
    closeShell(id);
  };

  const launchTerminal = useCallback(async () => {
    if (terminalBusy) return false;
    setTerminalBusy(true);
    try {
      const targetPath = verified.folder?.path ?? checkout;
      if (!targetPath) {
        const id = await openScratchTerminal(scope, () => mounted.current);
        if (!id || !mounted.current) return false;
        showShell(id, "Terminal", "");
        return true;
      }
      if (executionHost !== "local") {
        const live = await readWorkspaceFolder(account, targetPath);
        const opened = await openExecutionHostTerminal(scope, executionHost, live.path);
        if (!opened.id || !mounted.current) return false;
        showShell(opened.id, opened.title || "Terminal", live.path);
        return true;
      }
      const id = await openLinkedTerminal(scope, targetPath, () => mounted.current);
      if (!id || !mounted.current) return false;
      showShell(id, "Terminal", targetPath);
      return true;
    } catch (error) {
      if (mounted.current) notify({ tone: "error", message: failureText(error) });
      return false;
    } finally {
      if (mounted.current) setTerminalBusy(false);
    }
  }, [account, checkout, executionHost, scope, showShell, terminalBusy, verified.folder?.path]);

  const startShell = async () => {
    if ((await readWorkspaceShells(scope, thread.id)).length) return true;
    return launchTerminal();
  };

  const tools = workspaceToolset({
    entry: entryShim,
    scope,
    account,
    spaceId: space?.id,
    project: undefined,
    explorer,
    commandsRef,
    checkout,
    verified,
    stacked: !widened,
    simulatorActive: focused,
    preview: preview.surface,
    shells: shells.items,
    onEditWorkspace: verified.refresh,
    terminal: () =>
      workspaceTerminalTool({
        scope,
        workspaceId: thread.id,
        shells,
        waiting: verified.busy || terminalBusy,
        onStart: startShell,
        onGone: closeShell,
        onClose: setKillingShellId,
        onAgain: () => void launchTerminal(),
      }),
    machine:
      thread.worktreeMode === "machine"
        ? () => createElement(MachinePane, { scope, thread })
        : undefined,
    swarm: inSwarm ? () => createElement(SwarmPane, { scope, thread }) : undefined,
  });

  const killingShell = shells.items.find((item) => item.id === killingShellId);

  return {
    tools,
    explorer,
    preview,
    killingShell,
    killingShellId,
    setKillingShellId,
    killShell,
    focused,
  };
}
