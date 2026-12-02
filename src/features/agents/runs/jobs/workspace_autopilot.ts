import { invoke } from "@tauri-apps/api/core";
export { visibleAutopilotAvailable } from "@/features/agents/page/beta_modes";
import { useWorkspaceStore } from "@/features/app-windows";
import { currentWindows } from "@/features/app-windows";
import { layoutTabs } from "@/features/app-windows";
import { dockLeaves } from "@/features/app-windows";
import { useUserStore } from "@/features/account/core";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { isAPISessionTransitioning } from "@/api/client/session";
import { desktopOs } from "@/shared/platform/desktop_os";
import { useCompanionState } from "@/features/agents/tutor/cursor/companion_state";

export function autopilotStopShortcut(): string {
  return desktopOs() === "macos" ? "Cmd+Shift+Escape" : "Ctrl+Alt+Escape";
}

export function workspaceAutopilotContext(
  accountId: string,
  _legacySpaceId: string,
  desktopControl = false,
) {
  const spaceId = "";
  const state = useWorkspaceStore.getState();
  if (!accountId || isAPISessionTransitioning() || agentAccountId() !== accountId)
    throw new Error("The account changed. Start a new task in the current workspace.");
  return {
    accountId,
    desktopControl,
    askBeforeControl: desktopControl && useCompanionState.getState().presentation.ask === true,
    spaceId,
    spaceName: "",
    activeWindowId: state.activeWindowId,
    activePaneId: state.layout.focusedPaneId,
    activeTabId: state.layout.activeTabId,
    windows: currentWindows(state)
      .slice(0, 12)
      .map((window) => ({
        id: window.id,
        title: window.title,
        tabs: layoutTabs(window.layout)
          .slice(0, 30)
          .map((tab) => ({
            id: tab.id,
            title: tab.title,
            panes: dockLeaves(tab.root).map((pane) => {
              const view =
                pane.views.find((item) => item.id === pane.activeViewId) ?? pane.views[0];
              return { id: pane.id, app: view?.surfaceId, title: view?.title, route: view?.route };
            }),
          })),
      })),
  };
}
export async function startWorkspaceAutopilot(
  taskId: string,
  accountId: string,
  spaceId: string,
  desktopControl = false,
) {
  await invoke("agent_workspace_context", {
    taskId,
    context: workspaceAutopilotContext(accountId, spaceId, desktopControl),
    start: true,
  });
}
export function watchWorkspaceAutopilot(
  taskId: string,
  accountId: string,
  spaceId: string,
  stop: (reason?: string) => void,
  desktopControl = false,
) {
  let disposed = false;
  let previous = "";
  let pending = Promise.resolve();
  const update = () => {
    if (disposed) return;
    try {
      const context = workspaceAutopilotContext(accountId, spaceId, desktopControl);
      const encoded = JSON.stringify(context);
      if (encoded === previous) return;
      previous = encoded;
      pending = pending
        .then(async () => {
          if (!disposed) await invoke("agent_workspace_context", { taskId, context, start: false });
        })
        .catch((reason) => {
          if (!disposed) stop(String(reason));
        });
    } catch (reason) {
      stop(String(reason));
    }
  };
  const removers = [useWorkspaceStore.subscribe(update), useUserStore.subscribe(update)];
  update();
  return () => {
    disposed = true;
    removers.forEach((remove) => remove());
  };
}
