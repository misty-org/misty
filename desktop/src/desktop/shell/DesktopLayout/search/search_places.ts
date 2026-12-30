import { browserAvailable } from "@/shared/platform/os";
import { useMemo } from "react";
import type { WorkspaceView } from "@/features/app-windows";
import {
  spaceArtifactsPath,
  spaceChatPath,
  spaceTasksPath,
  useWindowSpace,
} from "@/features/spaces";
import { spaceIcons } from "@misty/ui";
import {
  Bot,
  Building2,
  CalendarClock,
  CalendarDays,
  Folder,
  Globe,
  PanelsTopLeft,
  Waypoints,
  type LucideIcon,
} from "lucide-react";
import { openWorkspaceRoute } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";

export interface SearchPlace {
  id: string;
  label: string;
  icon: LucideIcon;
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
        id: "work",
        label: "Work",
        icon: spaceIcons.agents,
        keywords: ["workspaces", "agents"],
        open: () => go("/build"),
      },
    ];
    if (spaceId)
      places.push(
        {
          id: "tasks",
          label: "Tasks",
          icon: PanelsTopLeft,
          shortcutId: "space.open_tasks",
          keywords: ["projects", "issues", "board"],
          open: () => go(spaceTasksPath(spaceId)),
        },
        {
          id: "social",
          label: "Social",
          icon: spaceIcons.chat,
          shortcutId: "app.open_chat",
          keywords: ["chat", "channels", "messages"],
          open: () => go(spaceChatPath(spaceId)),
        },
        {
          id: "artifacts",
          label: "Library",
          icon: spaceIcons.artifacts,
          open: () => go(spaceArtifactsPath(spaceId)),
        },
      );
    places.push(
      {
        id: "bots",
        label: "Bots",
        icon: Bot,
        keywords: ["schedules", "cron", "recurring"],
        open: () => go("/bots"),
      },
      {
        id: "office",
        label: "Office",
        icon: Building2,
        keywords: ["agents", "working", "activity", "map", "desks", "lounge"],
        open: () => go("/office"),
      },
      {
        id: "automations",
        label: "Automations",
        icon: CalendarClock,
        keywords: ["workflows", "schedules", "integrations", "accounts", "secrets", "tables"],
        open: () => go("/automations"),
      },
      {
        id: "calendar",
        label: "Calendar",
        icon: CalendarDays,
        open: () => go("/calendar"),
      },
      {
        id: "hub",
        label: "Hub",
        icon: Waypoints,
        keywords: ["extensions", "skills", "mcp", "devices", "agents"],
        open: () => go("/hub"),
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
