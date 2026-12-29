import { browserAvailable } from "@/shared/platform/os";
import { useEffect } from "react";
import {
  Bot,
  CalendarClock,
  CalendarDays,
  Folder,
  Globe,
  Hammer,
  MessagesSquare,
  PanelsTopLeft,
  Waypoints,
} from "lucide-react";
import { AppRail, IconButton, MenuCheckItem, spaceIcons, type AppRailItem } from "@misty/ui";
import { useSpaceWindowStore, type WorkspaceView } from "@/features/app-windows";
import { spaceArtifactsPath } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { openProjectsEvent } from "@/shared/lib/open_projects";
import { useShellUnread } from "./StatusActions";
import { useBotsCount } from "./bots/bot_chats";
import {
  globalPagePath,
  useNavigationOwner,
  useRailPins,
  useStatusBarVisibility,
  type ShellMode,
} from "./shell_modes";
import { revealDestination, revealPage, type RailSection } from "./use_shell_navigation";
import { SpaceSwitcher } from "./SpaceSwitcher";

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
  mode,
  section = "work",
  openSurface,
  side,
  onOpen,
}: {
  mode: ShellMode;
  section?: RailSection;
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
  const spaceId = useSpaceWindowStore((state) => state.identity.spaceId);
  const unread = useShellUnread();
  const botsWaiting = useBotsCount();
  const open = (route: string) => revealPage(route, onOpen);
  const tasksPath = globalPagePath("agent-tasks");
  useShortcutHandler("space.open_tasks", () => open(tasksPath), true);
  const filesPath = globalPagePath("files");
  useShortcutHandler("app.open_files", () => open(filesPath), true);
  useEffect(() => {
    const openTasks = () => revealDestination(tasksPath, onOpen, true);
    window.addEventListener(openProjectsEvent, openTasks);
    return () => window.removeEventListener(openProjectsEvent, openTasks);
  }, [tasksPath, onOpen]);

  const items: AppRailItem[] = [
    {
      id: "work",
      label: "Build",
      icon: <Hammer />,
      active: section === "work",
      onSelect: () => openSurface("workbench"),
    },
    {
      id: "bots",
      label: "Bots",
      icon: <Bot />,
      count: botsWaiting,
      active: section === "bots",
      onSelect: () => open(globalPagePath("bots")),
    },
    {
      id: "automations",
      label: "Automations",
      icon: <CalendarClock />,
      active: section === "automations",
      onSelect: () => open(globalPagePath("automations")),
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
    {
      id: "calendar",
      label: "Calendar",
      icon: <CalendarDays />,
      active: section === "calendar",
      onSelect: () => open(globalPagePath("calendar")),
    },
    {
      id: "tasks",
      group: "space",
      label: "Tasks",
      icon: <PanelsTopLeft />,
      active: section === "tasks",
      onSelect: () => open(tasksPath),
    },
    {
      id: "chats",
      group: "space",
      label: "Social",
      icon: <MessagesSquare />,
      count: unread,
      active: section === "chats",
      onSelect: () => openSurface("humans"),
    },
    {
      id: "library",
      group: "space",
      label: "Library",
      icon: <spaceIcons.artifacts />,
      active: section === "library",
      onSelect: () => open(spaceId ? spaceArtifactsPath(spaceId) : "/library"),
    },
  ];

  const endSlot = (
    <div className="flex flex-col items-center">
      <div data-rail-control="space">
        <SpaceSwitcher side={side} />
      </div>
      <div data-rail-control="hub">
        <IconButton
          label="Hub"
          tooltipSide={side === "left" ? "right" : "left"}
          aria-current={section === "hub" ? "page" : undefined}
          onClick={() => open(globalPagePath("hub"))}
        >
          <Waypoints />
        </IconButton>
      </div>
      {accountSlot}
    </div>
  );

  return (
    <AppRail
      side={side}
      autoHide={floating && autoHide.enabled}
      onAutoHideChange={floating ? autoHide.setEnabled : undefined}
      end={endSlot}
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
  );
}
