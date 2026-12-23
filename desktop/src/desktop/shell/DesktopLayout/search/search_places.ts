import { browserAvailable } from "@/shared/platform/os";
import { useMemo } from "react";
import type { WorkspaceView } from "@/features/app-windows";
import {
  spaceAgentsPath,
  spaceArtifactsPath,
  spaceChatPath,
  spaceTasksPath,
  useWindowSpace,
} from "@/features/spaces";
import { spaceIcons } from "@misty/ui";
import { CodeXml, Folder, Globe } from "lucide-react";
import { openWorkspaceRoute } from "@/desktop/shell/DesktopLayout/space_navigation";

export interface SearchPlace {
  id: string;
  label: string;
  icon: (typeof spaceIcons)[keyof typeof spaceIcons];
  shortcutId?: string;
  keywords?: readonly string[];
  open(): void;
}

export function useSearchPlaces(onOpen: (view: WorkspaceView) => void): SearchPlace[] {
  const space = useWindowSpace();
  const spaceId = space?.id ?? "";
  return useMemo(() => {
    const go = (route: string) => openWorkspaceRoute(route, onOpen);
    const places: SearchPlace[] = [
      {
        id: "agents",
        label: "Work",
        icon: spaceIcons.agents,
        open: () => go(spaceId ? spaceAgentsPath(spaceId) : "/work"),
      },
      {
        id: "editor",
        label: "Editor",
        icon: CodeXml,
        shortcutId: "app.open_editor",
        keywords: ["code", "ide", "git", "source", "files"],
        open: () => go("/editor"),
      },
    ];
    if (spaceId)
      places.push(
        {
          id: "projects",
          label: "Projects",
          icon: spaceIcons.projects,
          shortcutId: "space.open_tasks",
          open: () => go(spaceTasksPath(spaceId)),
        },
        {
          id: "chat",
          label: "Chat",
          icon: spaceIcons.chat,
          shortcutId: "app.open_chat",
          open: () => go(spaceChatPath(spaceId)),
        },
        {
          id: "artifacts",
          label: "Library",
          icon: spaceIcons.artifacts,
          open: () => go(spaceArtifactsPath(spaceId)),
        },
      );
    if (browserAvailable())
      places.push({
        id: "browser",
        label: "Browser",
        icon: Globe,
        open: () => go("/browser"),
      });
    places.push({
      id: "files",
      label: "Files",
      icon: Folder,
      shortcutId: "app.open_files",
      keywords: ["folders", "documents", "downloads", "finder", "disk"],
      open: () => go("/files"),
    });
    return places;
  }, [spaceId, onOpen]);
}
