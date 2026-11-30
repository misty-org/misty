import type { WorkspaceView } from "@/features/app-windows";
import { newWebTabRoute } from "@/features/browser";
import { AppsLauncher, useAppLauncher, useWindowSpace } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { spaceIcons } from "@misty/ui";
import { useFocusedRoute } from "./SpaceNavigator";
import { SidebarRow } from "./SidebarRow";
import { openWorkspaceRoute, openWorkspaceRouteIn } from "./space_navigation";

const filesRoute = "/agents?view=files";
const FilesIcon = spaceIcons.files;
const AppsIcon = spaceIcons.apps;
const BrowserIcon = spaceIcons.browser;
const ExploreIcon = spaceIcons.explore;

export function SidebarPlaces(props: { onOpen(view: WorkspaceView): void }) {
  const space = useWindowSpace();
  const focused = useFocusedRoute();
  const route = focused.split("?")[0];
  const explore = space ? `/spaces/${encodeURIComponent(space.id)}/explore` : "";
  const appsOpen = useAppLauncher((state) => state.open);
  const openFiles = () => openWorkspaceRouteIn(filesRoute, "tab", props.onOpen);
  const openApps = () => useAppLauncher.getState().setOpen(true);
  const openBrowser = () => openWorkspaceRouteIn(newWebTabRoute(), "tab", props.onOpen);
  const openExplore = () => {
    if (explore) openWorkspaceRouteIn(explore, "tab", props.onOpen);
  };
  useShortcutHandler("app.open_files", openFiles, Boolean(space));
  useShortcutHandler("app.open_apps", openApps, Boolean(space));
  useShortcutHandler("app.open_browser", openBrowser);
  useShortcutHandler("app.open_explore", openExplore, Boolean(space));

  return (
    <>
      <SidebarRow
        label="Files"
        icon={<FilesIcon aria-hidden="true" />}
        command="app.open_files"
        current={!appsOpen && focused === filesRoute}
        onOpen={openFiles}
      />
      <SidebarRow
        data-tour="rail-apps"
        label="Apps"
        icon={<AppsIcon aria-hidden="true" />}
        command="app.open_apps"
        current={appsOpen}
        disabled={!space}
        onOpen={openApps}
      />
      <SidebarRow
        label="Browser"
        icon={<BrowserIcon aria-hidden="true" />}
        command="app.open_browser"
        current={!appsOpen && route.startsWith("/browser/")}
        onOpen={openBrowser}
      />
      <SidebarRow
        data-tour="sidebar-explore"
        label="Explore"
        icon={<ExploreIcon aria-hidden="true" />}
        command="app.open_explore"
        current={!appsOpen && Boolean(explore) && route === explore}
        disabled={!explore}
        onOpen={openExplore}
      />
      {space ? (
        <AppsLauncher
          spaceId={space.id}
          onOpen={(target) => openWorkspaceRoute(target, props.onOpen)}
        />
      ) : null}
    </>
  );
}
