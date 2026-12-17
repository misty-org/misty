import { notify, type WorkspaceCardAction } from "@misty/ui";
import { activeLayoutView, useWorkspaceStore } from "@/features/app-windows";
import { failureText, revealWorktree } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { readWorkspaceFolder } from "./workspace_folder";
import { useFileTarget } from "./files/workspace_file_target";
import { workspaceRouteId } from "./catalog";
import { startCreatedWorkspace } from "./workspace_start";

export interface CardActionRequest {
  kind: "card";
  id: string;
  path?: string;
  action: WorkspaceCardAction;
}

async function folderAction(
  account: string,
  path: string,
  action: "copy-path" | "copy-branch" | "reveal",
  current: () => boolean,
) {
  try {
    const folder = await readWorkspaceFolder(account, path);
    if (!current() || folder.path !== path) return;
    if (action === "reveal") return await revealWorktree(account, path);
    const value = action === "copy-path" ? path : folder.git?.branch?.replace(/^refs\/heads\//, "");
    if (!value) throw new Error("There is no current branch.");
    await navigator.clipboard.writeText(value);
    if (current())
      notify({
        message: action === "copy-path" ? "Copied workspace path." : "Copied branch name.",
      });
  } catch (error) {
    if (current()) notify({ tone: "error", message: failureText(error) });
  }
}

// A card dispatches a one-shot gesture, never a persisted route command.
// Wait for this tab's verified checkout only. Leaving the tab, switching
// owners or issuing a different command cancels the request permanently.
export function runCardAction(
  scope: string,
  account: string,
  { id, path, action }: CardActionRequest,
  mounted: () => boolean,
  visit: () => void,
) {
  if (!mounted()) return;
  if (action === "copy-path" || action === "copy-branch" || action === "reveal") {
    let cancelled = false;
    if (path) void folderAction(account, path, action, () => !cancelled && mounted());
    return () => {
      cancelled = true;
    };
  }
  visit();
  const focused = () => activeLayoutView(useWorkspaceStore.getState().layout);
  const viewId = focused()?.id;
  const current = () =>
    mounted() && focused()?.id === viewId && workspaceRouteId(focused()?.route) === id;
  if (!viewId || !current()) return;
  if (!path) {
    if (action === "terminal")
      void startCreatedWorkspace(scope, id, undefined, "terminal", current, "");
    return;
  }
  let stopped = false;
  const stop = () => {
    stopped = true;
    releaseSource();
    releaseLayout();
    window.clearTimeout(timer);
  };
  const deliver = () => {
    if (stopped) return;
    if (!current()) return stop();
    const source = useFileTarget.getState().source;
    if (
      !source ||
      source.scope !== scope ||
      source.id !== id ||
      source.viewId !== viewId ||
      source.account !== account
    )
      return;
    stop();
    if (source.root !== path) {
      notify({ tone: "error", message: "The workspace folder changed. Choose the action again." });
      return;
    }
    if (action === "files") source.open();
    else source.run?.(action);
  };
  const releaseSource = useFileTarget.subscribe(deliver);
  const releaseLayout = useWorkspaceStore.subscribe(deliver);
  const timer = window.setTimeout(() => {
    stop();
    if (current()) notify({ tone: "error", message: "Check the linked folder and try again." });
  }, 10000);
  deliver();
  return stop;
}
