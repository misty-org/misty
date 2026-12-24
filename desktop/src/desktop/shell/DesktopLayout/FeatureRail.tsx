import { browserAvailable } from "@/shared/platform/os";
import { useEffect } from "react";
import {
  Blocks,
  CalendarDays,
  CodeXml,
  Folder,
  FolderTree,
  Globe,
  List,
  MessagesSquare,
  PanelsTopLeft,
} from "lucide-react";
import { AppRail, MenuCheckItem, spaceIcons, type AppRailItem } from "@misty/ui";
import { type WorkspaceView } from "@/features/app-windows";
import { spaceArtifactsPath, useSpacesStore } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { openProjectsEvent } from "@/shared/lib/open_projects";
import { useShellUnread } from "./StatusActions";
import {
  globalPagePath,
  useNavigationOwner,
  useRailPins,
  useStatusBarVisibility,
  type ShellMode,
} from "./shell_modes";
import { revealDestination, revealPage, type RailSection } from "./use_shell_navigation";
import { usePageSpaceContext } from "./page_space_context";
import { editorPath, workspacePath } from "./workbench/workspaces/catalog";

const autoHideRail = createDeviceSettingMap<boolean>({
  scope: "shell.workbench-rail-auto-hide.v1",
  normalize: (value) => (typeof value === "boolean" ? value : undefined),
});

export function useRailAutoHide(mode: ShellMode) {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  return {
    enabled: autoHideRail.useEntry(mode === "workbench" ? owner : undefined) ?? false,
    setEnabled: (enabled: boolean) => autoHideRail.set(owner, enabled),
  };
}

export function FeatureRail({
  autoHide,
  accountSlot,
  activeWorkspaceId,
  mode,
  section = "work",
  openSurface,
  side,
  onOpen,
}: {
  mode: ShellMode;
  section?: RailSection;
  activeWorkspaceId?: string;
  openSurface(target: ShellMode): void;
  side: "left" | "right";
  onOpen(view: WorkspaceView): void;
  autoHide: ReturnType<typeof useRailAutoHide>;
  accountSlot?: React.ReactNode;
}) {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  const { pinned, setPinned } = useRailPins(owner);
  const status = useStatusBarVisibility();
  const collapsed = useSidebarCollapsedStore((s) => s.collapsed);
  const workbench = mode === "workbench";
  const floating = workbench && !collapsed;
  const defaultSpaceId = useSpacesStore((s) => s.spaces[0]?.id ?? null);
  const pageContext = usePageSpaceContext();
  const unread = useShellUnread();
  const open = (route: string) => revealPage(route, onOpen);
  const openEditor = () => {
    if (activeWorkspaceId) revealDestination(editorPath(null, activeWorkspaceId), onOpen);
    else open(globalPagePath("editor"));
  };
  const openWork = () => {
    if (section === "editor" && activeWorkspaceId) {
      revealDestination(workspacePath(null, activeWorkspaceId), onOpen);
    } else {
      openSurface("workbench");
    }
  };
  const tasksPath = globalPagePath("agent-tasks");
  const calendarPath = globalPagePath("calendar");
  const memoryPath = globalPagePath("memory");
  const hubPath = globalPagePath("hub");
  const filesPath = globalPagePath("files");
  useShortcutHandler("space.open_tasks", () => open(tasksPath), true);
  useShortcutHandler("app.open_files", () => open(filesPath), true);
  useShortcutHandler("app.open_editor", openEditor, true);
  useEffect(() => {
    const openTasks = () => revealDestination(tasksPath, onOpen, true);
    window.addEventListener(openProjectsEvent, openTasks);
    return () => window.removeEventListener(openProjectsEvent, openTasks);
  }, [tasksPath, onOpen]);

  const librarySpaceId = pageContext.librarySpaceId ?? defaultSpaceId;
  const library = librarySpaceId ? spaceArtifactsPath(librarySpaceId) : "/library";

  const items: AppRailItem[] = [
    {
      id: "work",
      label: "Work",
      icon: <PanelsTopLeft />,
      active: section === "work",
      onSelect: openWork,
    },
    {
      id: "editor",
      label: "Editor",
      icon: <CodeXml />,
      active: section === "editor",
      onSelect: openEditor,
    },
    {
      id: "tasks",
      label: "Tasks",
      icon: <List />,
      active: section === "tasks",
      onSelect: () => open(tasksPath),
    },
    {
      id: "calendar",
      label: "Calendar",
      icon: <CalendarDays />,
      active: section === "calendar",
      onSelect: () => open(calendarPath),
    },
    {
      id: "memory",
      label: "Memory",
      icon: <FolderTree />,
      active: section === "memory",
      onSelect: () => open(memoryPath),
    },
    {
      id: "hub",
      label: "Hub",
      icon: <Blocks />,
      active: section === "hub",
      onSelect: () => open(hubPath),
    },
    {
      id: "chats",
      label: "Chats",
      icon: <MessagesSquare />,
      count: unread,
      active: section === "chats",
      onSelect: () => openSurface("humans"),
    },
    {
      id: "library",
      label: "Library",
      icon: <spaceIcons.artifacts />,
      active: section === "library",
      onSelect: () => open(library),
    },
    ...(browserAvailable()
      ? [
          {
            id: "browser",
            label: "Browser",
            icon: <Globe />,
            active: section === "browser",
            onSelect: () => open(globalPagePath("browser")),
          },
        ]
      : []),
    {
      id: "files",
      label: "Files",
      icon: <Folder />,
      active: section === "files",
      onSelect: () => open(filesPath),
    },
  ];

  return (
    <>
      <AppRail
        side={side}
        autoHide={floating && autoHide.enabled}
        onAutoHideChange={floating ? autoHide.setEnabled : undefined}
        end={accountSlot}
        moreOptions={
          <MenuCheckItem
            label="Show status bar"
            checked={status.visible}
            onCheckedChange={status.setVisible}
          />
        }
        items={items}
        pinned={pinned}
        onPinnedChange={setPinned}
      />
    </>
  );
}
