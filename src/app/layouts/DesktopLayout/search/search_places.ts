import { useMemo } from "react";
import type { WorkspaceView } from "@/features/app-windows";
import { newWebTabRoute } from "@/features/browser";
import { spaceArtifactsPath, spaceTasksPath, useWindowSpace } from "@/features/spaces";
import { spaceIcons } from "@misty/ui";
import {
  openNewTab,
  openWorkspaceRoute,
  openWorkspaceRouteIn,
} from "@/app/layouts/DesktopLayout/space_navigation";

export const filesRoute = "/agents?view=files";

export interface SearchPlace {
  id: string;
  label: string;
  icon: (typeof spaceIcons)[keyof typeof spaceIcons];
  shortcutId?: string;
  open(): void;
}

export function exploreRoute(spaceId: string) {
  return `/spaces/${encodeURIComponent(spaceId)}/explore`;
}

export function useSearchPlaces(onOpen: (view: WorkspaceView) => void): SearchPlace[] {
  const space = useWindowSpace();
  const spaceId = space?.id ?? "";
  return useMemo(() => {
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
        id: "files",
        label: "Files",
        icon: spaceIcons.files,
        shortcutId: "app.open_files",
        open: () => openWorkspaceRouteIn(filesRoute, "tab", onOpen),
      });
    if (spaceId)
      places.push({
        id: "projects",
        label: "Projects",
        icon: spaceIcons.projects,
        shortcutId: "space.open_tasks",
        open: () => openWorkspaceRoute(spaceTasksPath(spaceId), onOpen),
      });
    places.push({
      id: "browser",
      label: "Browser",
      icon: spaceIcons.browser,
      shortcutId: "app.open_browser",
      open: () => openWorkspaceRouteIn(newWebTabRoute(), "tab", onOpen),
    });
    if (spaceId)
      places.push({
        id: "artifacts",
        label: "Artifacts",
        icon: spaceIcons.artifacts,
        open: () => openWorkspaceRoute(spaceArtifactsPath(spaceId), onOpen),
      });
    return places;
  }, [spaceId, onOpen]);
}
