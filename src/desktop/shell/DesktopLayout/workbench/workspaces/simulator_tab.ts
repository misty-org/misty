// Orca's simulator tab is retained on reopen, the device session is not.
// Only an existing, non-archived local workspace can resolve this route.
import { spaceWindow, useWorkspaceStore } from "@/features/app-windows";
import { localPagePath } from "@/desktop/shell/DesktopLayout/shell_modes";
import { revealDestination } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import { workspacePath, type WorkspaceCatalog } from "./catalog";

export function simulatorPath(spaceId: string | null, id: string) {
  return localPagePath(spaceId, "workbench") + "?" + new URLSearchParams({ simulator: id });
}

export function simulatorWorkspace(
  spaceId: string | null,
  route: string,
  catalog: WorkspaceCatalog,
) {
  const id = new URLSearchParams(route.split("?")[1]).get("simulator");
  if (!id || route !== simulatorPath(spaceId, id)) return;
  return catalog.items.find((item) => item.id === id && !item.archived);
}

export function openSimulatorTab(
  spaceId: string | null,
  id: string,
  navigate: (route: string) => void,
  back = false,
) {
  if (spaceWindow().spaceId !== spaceId) return;
  const route = back ? workspacePath(spaceId, id) : simulatorPath(spaceId, id);
  revealDestination(route, (view) => {
    if (view.route === route && useWorkspaceStore.getState().focusView(view.id)) navigate(route);
  });
}
