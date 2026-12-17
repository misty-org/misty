import type { WorkspaceView } from "@/features/app-windows";
import { preloadSpaceSection, spaceArtifactsPath, useWindowSpace } from "@/features/spaces";
import { loadSpaceArtifacts } from "@/features/spaces/artifacts";
import { spaceIcons } from "@misty/ui";
import { useFocusedRoute } from "./SpaceNavigator";
import { SidebarRow } from "./SidebarRow";
import { openSidebarRoute } from "./space_navigation";

export function SidebarPlaces(props: { onOpen(view: WorkspaceView): void }) {
  const space = useWindowSpace();
  const route = useFocusedRoute().split("?")[0];
  const library = space ? spaceArtifactsPath(space.id) : "";
  if (!library) return null;
  return (
    <SidebarRow
      label="Library"
      icon={<spaceIcons.artifacts aria-hidden="true" />}
      current={route.startsWith(library) || (space?.is_personal && route === "/home/library")}
      onPointerEnter={() => {
        void preloadSpaceSection("artifacts").catch(() => undefined);
        if (space) void loadSpaceArtifacts(space.id);
      }}
      onFocus={() => {
        void preloadSpaceSection("artifacts").catch(() => undefined);
        if (space) void loadSpaceArtifacts(space.id);
      }}
      onOpen={(event) => openSidebarRoute(library, props.onOpen, event)}
    />
  );
}
