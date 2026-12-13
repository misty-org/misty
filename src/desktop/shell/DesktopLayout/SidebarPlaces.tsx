import { Waypoints } from "lucide-react";
import type { WorkspaceView } from "@/features/app-windows";
import {
  spaceArtifactsPath,
  spaceHubPath,
  spaceTasksPath,
  useWindowSpace,
} from "@/features/spaces";
import { loadSpaceArtifacts } from "@/features/spaces/artifacts";
import { preloadSpaceSection } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { spaceIcons } from "@misty/ui";
import { useEffect } from "react";
import { openProjectsEvent } from "@/shared/lib/open_projects";
import { useFocusedRoute } from "./SpaceNavigator";
import { SidebarRow } from "./SidebarRow";
import { openWorkspaceRoute } from "./space_navigation";

export function SidebarPlaces(props: { onOpen(view: WorkspaceView): void }) {
  const space = useWindowSpace();
  const route = useFocusedRoute().split("?")[0];
  const openProjects = () => {
    if (space) openWorkspaceRoute(spaceTasksPath(space.id), props.onOpen);
  };
  useShortcutHandler("space.open_tasks", openProjects, Boolean(space));
  useEffect(() => {
    if (!space) return;
    const open = () => openWorkspaceRoute(spaceTasksPath(space.id), props.onOpen);
    window.addEventListener(openProjectsEvent, open);
    return () => window.removeEventListener(openProjectsEvent, open);
  }, [space, props.onOpen]);

  const projects = space ? spaceTasksPath(space.id) : "";
  const library = space ? spaceArtifactsPath(space.id) : "";
  const hub = space ? spaceHubPath(space.id) : "";
  return (
    <>
      {hub ? (
        <SidebarRow
          label="Hub"
          icon={<Waypoints aria-hidden="true" />}
          current={route.startsWith(hub)}
          onPointerEnter={() => void preloadSpaceSection("hub").catch(() => undefined)}
          onFocus={() => void preloadSpaceSection("hub").catch(() => undefined)}
          onOpen={() => openWorkspaceRoute(hub, props.onOpen)}
        />
      ) : null}
      {projects ? (
        <SidebarRow
          label="Projects"
          command="space.open_tasks"
          icon={<spaceIcons.projects aria-hidden="true" />}
          current={route.startsWith(projects)}
          onPointerEnter={() => void preloadSpaceSection("tasks").catch(() => undefined)}
          onFocus={() => void preloadSpaceSection("tasks").catch(() => undefined)}
          onOpen={openProjects}
        />
      ) : null}
      {library ? (
        <SidebarRow
          label="Library"
          icon={<spaceIcons.artifacts aria-hidden="true" />}
          current={route.startsWith(library)}
          onPointerEnter={() => {
            void preloadSpaceSection("artifacts").catch(() => undefined);
            if (space) void loadSpaceArtifacts(space.id);
          }}
          onFocus={() => {
            void preloadSpaceSection("artifacts").catch(() => undefined);
            if (space) void loadSpaceArtifacts(space.id);
          }}
          onOpen={() => openWorkspaceRoute(library, props.onOpen)}
        />
      ) : null}
    </>
  );
}
