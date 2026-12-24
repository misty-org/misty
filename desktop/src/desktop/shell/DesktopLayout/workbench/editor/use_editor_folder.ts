import { useCallback, useEffect } from "react";
import type { WorkspaceEntry } from "@misty/ui";
import { useProjectListResource, useProjectRepositoryStore, type Space } from "@/features/spaces";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { worktreesChanged } from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { usePlacedFolder } from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import { useWorkspaceCheckoutStatus } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_checkout_status";
import { useWatchedCheckout } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/watch_checkout";
import {
  useVerifiedFolder,
  useWorkspaceFolder,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_folder";

/** The workspace's project and the folder it works in, checked again whenever it may have moved. */
export function useEditorFolder(scope: string, entry: WorkspaceEntry, space?: Space) {
  const spaceId = space?.id ?? "";
  const project = (useProjectListResource(spaceId).data ?? []).find(
    (item) =>
      !!space && item.space_id === space.id && item.id === entry.projectId && !item.archived_at,
  );
  const projectCheckout = useProjectRepositoryStore((state) =>
    project && Object.hasOwn(state.byProjectId, project.id)
      ? state.byProjectId[project.id]
      : undefined,
  );
  const { account } = useNavigationOwner();
  const bound = useWorkspaceFolder(scope, entry.id);
  const checkout = usePlacedFolder(scope, bound ?? projectCheckout);
  const verified = useVerifiedFolder(account, checkout);
  const refreshFolder = verified.refresh;
  const refreshCheckout = useCallback(() => {
    refreshFolder();
    worktreesChanged.run(scope);
  }, [refreshFolder, scope]);
  useCheckoutUpdates(checkout ?? "", refreshCheckout);
  useWorkspaceCheckoutStatus(scope, entry.id, checkout, verified.folder, !!verified.error);
  useWatchedCheckout(account, checkout, verified.folder?.path);
  // The folder can be moved or unmounted while another app is in front.
  useEffect(() => {
    if (!checkout) return;
    window.addEventListener("focus", refreshFolder);
    return () => window.removeEventListener("focus", refreshFolder);
  }, [checkout, refreshFolder]);
  return { account, project, bound, checkout, verified };
}
