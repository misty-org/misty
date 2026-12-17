import { useMemo } from "react";
import type { WorkspaceView } from "@/features/app-windows";
import {
  spaceAgentsPath,
  spaceArtifactsPath,
  spaceTasksPath,
  useWindowSpace,
} from "@/features/spaces";
import { spaceIcons } from "@misty/ui";
import { ListTree, Workflow, CalendarClock } from "lucide-react";
import { localPagePath } from "@/desktop/shell/DesktopLayout/shell_modes";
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
  keywords?: readonly string[];
  open(): void;
}

export function useSearchPlaces(
  onOpen: (view: WorkspaceView) => void,
  newTab = false,
): SearchPlace[] {
  const space = useWindowSpace();
  const spaceId = space?.id ?? "";
  const personal = !space || space.is_personal;
  return useMemo(() => {
    const go = (route: string) =>
      newTab ? openWorkspaceRouteIn(route, "tab", onOpen) : openWorkspaceRoute(route, onOpen);
    const places: SearchPlace[] = personal
      ? []
      : [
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
    places.push({
      id: "agents",
      label: "Agents",
      icon: spaceIcons.agents,
      open: () => go(personal ? "/home/agents" : spaceAgentsPath(spaceId)),
    });
    if (spaceId)
      places.push({
        id: "agent-threads",
        label: "Agent threads",
        icon: ListTree,
        open: () => go(localPagePath(spaceId, "agent-threads")),
      });
    // T3 Code CommandPalette "Open workflows", adapted to Space navigation.
    if (spaceId) {
      const route = localPagePath(spaceId, "automations");
      places.push(
        {
          id: "workflows",
          label: "Open workflows",
          icon: Workflow,
          keywords: ["workflow", "automations", "definitions", "approval", "needs you"],
          open: () => go(route + "?view=workflows"),
        },
        {
          id: "automations",
          label: "Open schedules",
          icon: CalendarClock,
          keywords: ["schedule", "scheduled tasks", "automations", "timer"],
          open: () => go(route),
        },
        {
          id: "automation-runs",
          label: "Schedule runs",
          icon: CalendarClock,
          keywords: ["automations", "history", "rerun"],
          open: () => go(route + "?view=runs"),
        },
      );
    }
    return places;
  }, [spaceId, personal, onOpen, newTab]);
}
