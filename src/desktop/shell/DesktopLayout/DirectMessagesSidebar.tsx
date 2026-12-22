import { spaceWindow, type WorkspaceView } from "@/features/app-windows";
import { DirectMessagesSidebar as Sidebar } from "@/features/spaces/chat/sidebar/DirectMessagesSidebar";
import { useFocusedRoute } from "./SpaceNavigator";
import { openSidebarRoute } from "./space_navigation";
export function DirectMessagesSidebar({
  spaceId,
  onOpen,
}: {
  spaceId: string | null;
  onOpen(view: WorkspaceView): void;
}) {
  const route = useFocusedRoute();
  return (
    <Sidebar
      windowKey={() => spaceWindow().key}
      spaceId={spaceId}
      route={route}
      open={(path) => openSidebarRoute(path, onOpen)}
    />
  );
}
