import { openPersonBrowser } from "@/features/agents";
import {
  activeLayoutView,
  pageOfRoute,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { globalPagePath } from "./shell_modes";
import { revealPage } from "./use_shell_navigation";

/** Shows the person's own browser tabs, which live in Work's toolkit. */
export function showPersonBrowser(onOpen: (view: WorkspaceView) => void) {
  openPersonBrowser();
  const route = activeLayoutView(useWorkspaceStore.getState().layout)?.route;
  if (!route || pageOfRoute(route) !== "work") revealPage(globalPagePath("workbench"), onOpen);
}
