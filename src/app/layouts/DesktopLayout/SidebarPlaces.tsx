import type { WorkspaceView } from "@/features/app-windows";
import { spaceTasksPath, useWindowSpace } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { spaceIcons } from "@misty/ui";
import { useEffect } from "react";
import { openProjectsEvent } from "@/shared/lib/open_projects";
import { useFocusedRoute } from "./SpaceNavigator";
import { SidebarRow } from "./SidebarRow";
import { exploreRoute } from "./search/search_places";
import { openWorkspaceRoute, openWorkspaceRouteIn } from "./space_navigation";

export function SidebarPlaces(props: { onOpen(view: WorkspaceView): void }) {
  const space = useWindowSpace();
  const route = useFocusedRoute().split("?")[0];
  const explore = space ? exploreRoute(space.id) : "";
  const openExplore = () => {
    if (explore) openWorkspaceRouteIn(explore, "tab", props.onOpen);
  };
  const openProjects = () => {
    if (space) openWorkspaceRoute(spaceTasksPath(space.id), props.onOpen);
  };
  useShortcutHandler("app.open_explore", openExplore, Boolean(space));
  useShortcutHandler("space.open_tasks", openProjects, Boolean(space));
  useEffect(() => {
    if (!space) return;
    const open = () => openWorkspaceRoute(spaceTasksPath(space.id), props.onOpen);
    window.addEventListener(openProjectsEvent, open);
    return () => window.removeEventListener(openProjectsEvent, open);
  }, [space, props.onOpen]);

  const projects = space ? spaceTasksPath(space.id) : "";
  return (
    <>
      {explore ? (
        <SidebarRow
          label="Explore"
          command="app.open_explore"
          icon={<spaceIcons.explore aria-hidden="true" />}
          current={route === explore}
          onOpen={openExplore}
        />
      ) : null}
      {projects ? (
        <SidebarRow
          label="Projects"
          command="space.open_tasks"
          icon={<spaceIcons.projects aria-hidden="true" />}
          current={route.startsWith(projects)}
          onOpen={openProjects}
        />
      ) : null}
    </>
  );
}
