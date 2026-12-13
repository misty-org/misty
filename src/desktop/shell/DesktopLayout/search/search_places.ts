import { useMemo } from "react";
import { Waypoints } from "lucide-react";
import type { WorkspaceView } from "@/features/app-windows";
import {
  spaceArtifactsPath,
  spaceHubPath,
  spaceTasksPath,
  useWindowSpace,
} from "@/features/spaces";
import { spaceIcons } from "@misty/ui";
import {
  openNewTab,
  openWorkspaceRoute,
  openWorkspaceRouteIn,
} from "@/desktop/shell/DesktopLayout/space_navigation";

export interface SearchPlace {
  id: string;
  label: string;
  icon: (typeof spaceIcons)[keyof typeof spaceIcons];
  shortcutId?: string;
  open(): void;
}

export function useSearchPlaces(
  onOpen: (view: WorkspaceView) => void,
  newTab = false,
): SearchPlace[] {
  const space = useWindowSpace();
  const spaceId = space?.id ?? "";
  return useMemo(() => {
    const go = (route: string) =>
      newTab ? openWorkspaceRouteIn(route, "tab", onOpen) : openWorkspaceRoute(route, onOpen);
    const places: SearchPlace[] = [
      {
        id: "chat",
        label: "Chat",
        icon: spaceIcons.chat,
        shortcutId: "app.open_chat",
        open: () => openNewTab(onOpen),
      },
    ];
    if (spaceId)
      places.push({
        id: "hub",
        label: "Hub",
        icon: Waypoints,
        open: () => go(spaceHubPath(spaceId)),
      });
    if (spaceId)
      places.push({
        id: "projects",
        label: "Projects",
        icon: spaceIcons.projects,
        shortcutId: "space.open_tasks",
        open: () => go(spaceTasksPath(spaceId)),
      });
    if (spaceId)
      places.push({
        id: "artifacts",
        label: "Library",
        icon: spaceIcons.artifacts,
        open: () => go(spaceArtifactsPath(spaceId)),
      });
    return places;
  }, [spaceId, onOpen, newTab]);
}
