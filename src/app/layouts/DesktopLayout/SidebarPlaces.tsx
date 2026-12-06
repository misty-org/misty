import type { WorkspaceView } from "@/features/app-windows";
import { newWebTabRoute } from "@/features/browser";
import { spaceTasksPath, useWindowSpace } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { spaceIcons } from "@misty/ui";
import { useFocusedRoute } from "./SpaceNavigator";
import { SidebarRow } from "./SidebarRow";
import { exploreRoute, filesRoute } from "./search/search_places";
import { openWorkspaceRoute, openWorkspaceRouteIn } from "./space_navigation";

export function SidebarPlaces(props: { onOpen(view: WorkspaceView): void }) {
  const space = useWindowSpace();
  const route = useFocusedRoute().split("?")[0];
  const explore = space ? exploreRoute(space.id) : "";
  const openFiles = () => openWorkspaceRouteIn(filesRoute, "tab", props.onOpen);
  const openBrowser = () => openWorkspaceRouteIn(newWebTabRoute(), "tab", props.onOpen);
  const openExplore = () => {
    if (explore) openWorkspaceRouteIn(explore, "tab", props.onOpen);
  };
  const openProjects = () => {
    if (space) openWorkspaceRoute(spaceTasksPath(space.id), props.onOpen);
  };
  useShortcutHandler("app.open_files", openFiles, Boolean(space));
  useShortcutHandler("app.open_browser", openBrowser);
  useShortcutHandler("app.open_explore", openExplore, Boolean(space));
  useShortcutHandler("space.open_tasks", openProjects, Boolean(space));

  const projects = space ? spaceTasksPath(space.id) : "";
  return (
    <>
      <SidebarRow
        label="Explore"
        command="app.open_explore"
        icon={<spaceIcons.explore aria-hidden="true" />}
        current={Boolean(explore) && route === explore}
        disabled={!explore}
        onOpen={openExplore}
      />
      <SidebarRow
        label="Projects"
        command="space.open_tasks"
        icon={<spaceIcons.projects aria-hidden="true" />}
        current={Boolean(projects) && route.startsWith(projects)}
        disabled={!projects}
        onOpen={openProjects}
      />
    </>
  );
}
