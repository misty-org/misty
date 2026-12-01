import { useEffect } from "react";
import type { WorkspaceView } from "@/features/app-windows";
import { newWebTabRoute } from "@/features/browser";
import {
  AppsLauncher,
  spaceArtifactsPath,
  spaceTasksPath,
  useAppLauncher,
  useWindowSpace,
} from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { spaceIcons } from "@misty/ui";
import { useFocusedRoute } from "./SpaceNavigator";
import { SidebarMore, SidebarPinnedPlaces, type SidebarPlace } from "./SidebarPins";
import { useSidebarPins, type SidebarPlaceId } from "./sidebar_pins_store";
import { openWorkspaceRoute, openWorkspaceRouteIn } from "./space_navigation";

const filesRoute = "/agents?view=files";

export function SidebarPlaces(props: { onOpen(view: WorkspaceView): void }) {
  const space = useWindowSpace();
  const focused = useFocusedRoute();
  const route = focused.split("?")[0];
  const explore = space ? `/spaces/${encodeURIComponent(space.id)}/explore` : "";
  const projects = space ? spaceTasksPath(space.id) : "";
  const artifacts = space ? spaceArtifactsPath(space.id) : "";
  const appsOpen = useAppLauncher((state) => state.open);
  const openFiles = () => openWorkspaceRouteIn(filesRoute, "tab", props.onOpen);
  const openApps = () => useAppLauncher.getState().setOpen(true);
  const openBrowser = () => openWorkspaceRouteIn(newWebTabRoute(), "tab", props.onOpen);
  const openExplore = () => {
    if (explore) openWorkspaceRouteIn(explore, "tab", props.onOpen);
  };
  const openProjects = () => {
    if (projects) openWorkspaceRoute(projects, props.onOpen);
  };
  const openArtifacts = () => {
    if (artifacts) openWorkspaceRoute(artifacts, props.onOpen);
  };
  useEffect(() => void useSidebarPins.getState().load(), []);
  useShortcutHandler("app.open_files", openFiles, Boolean(space));
  useShortcutHandler("app.open_apps", openApps, Boolean(space));
  useShortcutHandler("app.open_browser", openBrowser);
  useShortcutHandler("app.open_explore", openExplore, Boolean(space));
  useShortcutHandler("space.open_tasks", openProjects, Boolean(space));

  const places: Record<SidebarPlaceId, SidebarPlace> = {
    files: {
      label: "Files",
      icon: spaceIcons.files,
      command: "app.open_files",
      current: !appsOpen && focused === filesRoute,
      open: openFiles,
    },
    apps: {
      label: "Apps",
      icon: spaceIcons.apps,
      command: "app.open_apps",
      tour: "rail-apps",
      current: appsOpen,
      disabled: !space,
      open: openApps,
    },
    browser: {
      label: "Browser",
      icon: spaceIcons.browser,
      command: "app.open_browser",
      current: !appsOpen && route.startsWith("/browser/"),
      open: openBrowser,
    },
    artifacts: {
      label: "Artifacts",
      icon: spaceIcons.artifacts,
      current: !appsOpen && Boolean(artifacts) && route === artifacts,
      hidden: !space,
      open: openArtifacts,
    },
    explore: {
      label: "Explore",
      icon: spaceIcons.explore,
      command: "app.open_explore",
      tour: "sidebar-explore",
      current: !appsOpen && Boolean(explore) && route === explore,
      disabled: !explore,
      open: openExplore,
    },
    projects: {
      label: "Projects",
      icon: spaceIcons.projects,
      command: "space.open_tasks",
      current: !appsOpen && Boolean(projects) && route === projects,
      hidden: !space,
      open: openProjects,
    },
  };

  return (
    <>
      <SidebarPinnedPlaces places={places} />
      <SidebarMore places={places} />
      {space ? (
        <AppsLauncher
          spaceId={space.id}
          onOpen={(target) => openWorkspaceRoute(target, props.onOpen)}
        />
      ) : null}
    </>
  );
}
