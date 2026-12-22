import { useEffect } from "react";
import { Blocks, Globe, List, MessagesSquare, PanelsTopLeft } from "lucide-react";
import { AppRail, MenuCheckItem, spaceIcons, type AppRailItem } from "@misty/ui";
import { PluginRuntime, pluginScope } from "@/features/plugins";
import { useSpaceWindowStore, type WorkspaceView } from "@/features/app-windows";
import {
  spaceArtifactsPath,
  spaceChatPath,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { openProjectsEvent } from "@/shared/lib/open_projects";
import { useShellUnread } from "./StatusActions";
import {
  defaultPins,
  globalPagePath,
  railPins,
  useNavigationOwner,
  useStatusBarVisibility,
  type ShellMode,
} from "./shell_modes";
import { revealDestination, revealPage, type RailSection } from "./use_shell_navigation";
import { usePageSpaceContext } from "./page_space_context";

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
  const pinned = railPins.useEntry(owner) ?? defaultPins;
  const status = useStatusBarVisibility();
  const collapsed = useSidebarCollapsedStore((s) => s.collapsed);
  const workbench = mode === "workbench";
  const floating = workbench && !collapsed;
  const space = useWindowSpace();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const defaultSpaceId = useSpacesStore((s) => s.spaces[0]?.id ?? null);
  const pageContext = usePageSpaceContext();
  const unread = useShellUnread();
  const open = (route: string) => revealPage(route, onOpen);
  const tasksPath = globalPagePath("agent-tasks");
  const hubPath = globalPagePath("hub");
  useShortcutHandler("space.open_tasks", () => open(tasksPath), true);
  useEffect(() => {
    const openTasks = () => revealDestination(tasksPath, onOpen, true);
    window.addEventListener(openProjectsEvent, openTasks);
    return () => window.removeEventListener(openProjectsEvent, openTasks);
  }, [tasksPath, onOpen]);

  const chatsSpaceId = pageContext.chatsSpaceId ?? defaultSpaceId;
  const librarySpaceId = pageContext.librarySpaceId ?? defaultSpaceId;
  const chats =
    pageContext.chatsView === "dms"
      ? "/chats"
      : chatsSpaceId
        ? spaceChatPath(chatsSpaceId)
        : "/chats";
  const library = librarySpaceId ? spaceArtifactsPath(librarySpaceId) : "/library";

  const items: AppRailItem[] = [
    {
      id: "work",
      label: "Work",
      icon: <PanelsTopLeft />,
      active: section === "work",
      onSelect: () => openSurface("workbench"),
    },
    {
      id: "browser",
      label: "Browser",
      icon: <Globe />,
      active: section === "browser",
      onSelect: () => open(globalPagePath("browser")),
    },
    {
      id: "tasks",
      label: "Tasks",
      icon: <List />,
      active: section === "tasks",
      onSelect: () => open(tasksPath),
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
  ];

  return (
    <>
      {account && (!id || space?.id === id) && (
        <PluginRuntime scope={pluginScope(account, profile, id)} workspace={!!id} />
      )}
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
        onPinnedChange={(next) => railPins.set(owner, next)}
      />
    </>
  );
}
