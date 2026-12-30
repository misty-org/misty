import type { Space } from "@/features/spaces";
import { UnifiedTasksPage } from "@/features/spaces/space_screens";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useBuildThreadsState } from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useWorkspaceCatalog } from "@/desktop/shell/DesktopLayout/build-page/workspaces/catalog";
import {
  openCheckoutChanges,
  repositoryWorkspaceActions,
  taskWorkspaceActions,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/task_workspace";

/** Tasks, with what opens or starts the Build thread of a task, an issue or a pull request. */
export function TasksTab({
  account,
  scope,
  space,
}: {
  account: string;
  scope: string;
  space?: Space;
}) {
  const desktop = hasTauriInternals();
  const { threads } = useBuildThreadsState(desktop ? scope : undefined);
  const catalog = useWorkspaceCatalog(desktop ? scope : undefined);
  const owner = { account, scope };
  return (
    <UnifiedTasksPage
      space={space}
      externalSidebar
      onOpenInBuild={desktop ? (checkout) => void openCheckoutChanges(owner, checkout) : undefined}
      workspaceFor={desktop ? taskWorkspaceActions(owner, threads, catalog) : undefined}
      startRepositoryWorkspace={desktop ? repositoryWorkspaceActions(owner) : undefined}
    />
  );
}
