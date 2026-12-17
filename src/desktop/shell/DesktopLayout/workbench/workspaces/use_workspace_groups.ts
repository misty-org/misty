// Orca child-workspaces-toggle-target.ts and sleeping-workspaces-visibility.ts, MIT © 2026 Lovecast Inc.
import { useMemo } from "react";
import { useShortcutHandler } from "@/features/shortcuts";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { toggleSleepingWorkspaces, updateLocalWorkspace, type WorkspaceCatalog } from "./catalog";
import { projectWorkspaceTree } from "./workspace_lineage";

function reveal() {
  const sidebar = useSidebarCollapsedStore.getState();
  if (sidebar.collapsed) sidebar.toggle();
}

export function useWorkspaceGroups(
  scope: string,
  catalog: WorkspaceCatalog,
  active: string | undefined,
  enabled: boolean,
) {
  const tree = useMemo(() => projectWorkspaceTree(catalog, active), [catalog, active]);
  const target = () => {
    const hovered = document.querySelector<HTMLElement>("[data-workspace-entry]:hover")?.dataset
      .workspaceEntry;
    return tree.toggleTarget(hovered?.startsWith("local:") ? hovered.slice(6) : active);
  };
  useShortcutHandler(
    "workspace.toggle_sleeping",
    () => {
      toggleSleepingWorkspaces(scope);
      if (!catalog.showSleeping) reveal();
    },
    enabled,
  );
  useShortcutHandler(
    "workspace.toggle_children",
    () => {
      const id = target();
      if (!id) return false;
      const folded = !tree.byId.get(id)?.folded;
      updateLocalWorkspace(scope, id, { folded });
      if (!folded) reveal();
    },
    () => enabled && !!target(),
  );
  return tree;
}
