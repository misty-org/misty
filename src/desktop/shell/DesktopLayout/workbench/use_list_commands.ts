// Orca app-command-handlers.ts and worktree-list reveal, MIT © 2026 Lovecast Inc.
import { useRef } from "react";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { useShortcutHandler } from "@/features/shortcuts";
import { defaults, preferences } from "./preferences";

function showList() {
  const sidebar = useSidebarCollapsedStore.getState();
  if (sidebar.collapsed) sidebar.toggle();
}

export function useListCommands(scope: string, enabled: boolean, hasProjects: boolean) {
  const focusWorkspacesRef = useRef<(() => void) | null>(null);
  useShortcutHandler(
    "workspace.focus_list",
    () => {
      if (!focusWorkspacesRef.current) return false;
      showList();
      focusWorkspacesRef.current();
    },
    enabled,
  );
  useShortcutHandler(
    "workspace.toggle_projects",
    () => {
      showList();
      preferences.set(scope, (previous = defaults) => {
        const collapsed = previous.collapsed;
        return {
          ...previous,
          collapsed: collapsed.includes("projects")
            ? collapsed.filter((id) => id !== "projects")
            : [...collapsed, "projects"],
        };
      });
    },
    enabled && hasProjects,
  );
  return focusWorkspacesRef;
}
