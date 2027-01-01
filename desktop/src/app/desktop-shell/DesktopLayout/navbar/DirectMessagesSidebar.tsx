import type { WorkspaceView } from "@app/windows";
import { DirectMessagesSidebar as Sidebar } from "@features/spaces/sidebar";
import { useFocusedRoute } from "./SpaceNavigator";
import { openSidebarRoute } from "@app/shell/spaceNavigation";
export function DirectMessagesSidebar({
  spaceId,
  onOpen,
}: {
  spaceId: string | null;
  onOpen(view: WorkspaceView): void;
}) {
  const route = useFocusedRoute();
  return (
    <Sidebar spaceId={spaceId} route={route} open={(path) => openSidebarRoute(path, onOpen)} />
  );
}
