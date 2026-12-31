import { browserAvailable } from "@/shared/platform/os";
import { useMemo } from "react";
import type { WorkspaceView } from "@/features/app-windows";
import { openSettings } from "@/features/settings";
import {
  spaceArtifactsPath,
  spaceChatPath,
  spaceTasksPath,
  useWindowSpace,
} from "@/features/spaces";
import { spaceIcons } from "@misty-ui/desktop";
import {
  CalendarClock,
  CalendarDays,
  Folder,
  Globe,
  Hammer,
  Inbox,
  ListTodo,
  Settings,
  Waypoints,
  type LucideIcon,
} from "lucide-react";
import { openWorkspaceRoute } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import { useInboxPopover } from "@/desktop/shell/DesktopLayout/inbox/InboxButton";

export interface SearchPlace {
  id: string;
  label: string;
  detail?: string;
  icon: LucideIcon;
  shortcutId?: string;
  keywords?: readonly string[];
  open(): void;
}

export function useSearchPlaces(onOpen: (view: WorkspaceView) => void): SearchPlace[] {
  const space = useWindowSpace();
  const spaceId = space?.id ?? "";
  const spaceName = space?.name ?? "";
  return useMemo(() => {
    const go = (route: string) => openWorkspaceRoute(route, onOpen);
    const places: SearchPlace[] = [
      {
        id: "build",
        label: "Build",
        detail: "Threads, Bots, Automations",
        icon: Hammer,
        keywords: ["work", "workspaces", "threads", "projects", "agents", "bots", "code"],
        open: () => go("/build"),
      },
    ];
    if (spaceId)
      places.push({
        id: "tasks",
        label: "Tasks",
        detail: spaceName || undefined,
        icon: ListTodo,
        shortcutId: "space.open_tasks",
        keywords: ["projects", "issues", "board", "cycles"],
        open: () => go(spaceTasksPath(spaceId)),
      });
    places.push({
      id: "automations",
      label: "Automations",
      detail: "Workflows",
      icon: CalendarClock,
      keywords: ["workflows", "schedules", "triggers", "accounts", "secrets", "tables"],
      open: () => go("/automations"),
    });
    if (browserAvailable())
      places.push({
        id: "browser",
        label: "Browser",
        detail: "Personal tabs",
        icon: Globe,
        keywords: ["web", "tabs", "bookmarks"],
        open: () => go("/browser"),
      });
    places.push(
      {
        id: "files",
        label: "Files",
        detail: "This computer",
        icon: Folder,
        shortcutId: "app.open_files",
        keywords: ["folders", "documents", "downloads", "finder", "disk"],
        open: () => go("/files"),
      },
      {
        id: "calendar",
        label: "Calendar",
        detail: "All Spaces",
        icon: CalendarDays,
        keywords: ["events", "schedule", "dates"],
        open: () => go("/calendar"),
      },
    );
    if (spaceId)
      places.push(
        {
          id: "social",
          label: "Social",
          detail: spaceName || undefined,
          icon: spaceIcons.chat,
          shortcutId: "app.open_chat",
          keywords: ["chat", "channels", "messages", "dm"],
          open: () => go(spaceChatPath(spaceId)),
        },
        {
          id: "artifacts",
          label: "Library",
          detail: spaceName || undefined,
          icon: spaceIcons.artifacts,
          keywords: ["docs", "notebooks", "sheets", "slides", "whiteboards"],
          open: () => go(spaceArtifactsPath(spaceId)),
        },
      );
    places.push(
      {
        id: "hub",
        label: "Hub",
        detail: "Extensions, Agents, Devices",
        icon: Waypoints,
        keywords: ["extensions", "skills", "mcp", "devices", "storage", "git", "health"],
        open: () => go("/hub"),
      },
      {
        id: "inbox",
        label: "Inbox",
        detail: "Activity and approvals",
        icon: Inbox,
        keywords: ["notifications", "approvals", "mentions", "needs you", "working"],
        open: () => useInboxPopover.getState().setOpen(true),
      },
      {
        id: "settings",
        label: "Settings",
        detail: "Appearance, Shortcuts, Account",
        icon: Settings,
        shortcutId: "app.open_settings",
        keywords: ["preferences", "appearance", "shortcuts", "voice", "profile"],
        open: () => openSettings(),
      },
    );
    return places;
  }, [spaceId, spaceName, onOpen]);
}
