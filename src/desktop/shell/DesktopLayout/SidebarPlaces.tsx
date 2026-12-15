import { Waypoints } from "lucide-react";
import type { WorkspaceView } from "@/features/app-windows";
import {
  spaceAgentsPath,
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
import { openSidebarRoute } from "./space_navigation";

export function SidebarPlaces(props: { onOpen(view: WorkspaceView): void }) {
  const space = useWindowSpace();
  const route = useFocusedRoute().split("?")[0];
  const openProjects = (event?: React.MouseEvent) => {
    if (space) openSidebarRoute(spaceTasksPath(space.id), props.onOpen, event);
  };
  useShortcutHandler("space.open_tasks", () => openProjects(), Boolean(space));
  useEffect(() => {
    if (!space) return;
    const open = () => openSidebarRoute(spaceTasksPath(space.id), props.onOpen);
    window.addEventListener(openProjectsEvent, open);
    return () => window.removeEventListener(openProjectsEvent, open);
  }, [space, props.onOpen]);

  const hub = space ? spaceHubPath(space.id) : "";
  const projects = space ? spaceTasksPath(space.id) : "";
  const library = space ? spaceArtifactsPath(space.id) : "";
  const shared = space && !space.is_personal;
  const agents = shared ? spaceAgentsPath(space.id) : "";
  return (
    <>
      {hub ? (
        <SidebarRow
          label="Hub"
          icon={<Waypoints aria-hidden="true" />}
          current={route.startsWith(hub)}
          onPointerEnter={() => void preloadSpaceSection("hub").catch(() => undefined)}
          onFocus={() => void preloadSpaceSection("hub").catch(() => undefined)}
          onOpen={(event) => openSidebarRoute(hub, props.onOpen, event)}
        />
      ) : null}
      {projects ? (
        <SidebarRow
          label="Projects"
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
      ) : null}
      {agents && (
        <SidebarRow
          label="Agents"
          icon={<spaceIcons.agents aria-hidden="true" />}
          current={route === agents}
          onFocus={() => void preloadSpaceSection("agents").catch(() => undefined)}
          onPointerEnter={() => void preloadSpaceSection("agents").catch(() => undefined)}
          onOpen={(event) => openSidebarRoute(agents, props.onOpen, event)}
        />
      )}
    </>
  );
}
