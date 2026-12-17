import { useEffect } from "react";
import {
  Bell,
  BookOpen,
  Blocks,
  CalendarClock,
  Crosshair,
  Kanban,
  List,
  MessagesSquare,
  PanelsTopLeft,
  Smartphone,
  SquareTerminal,
} from "lucide-react";
import { AppRail, MenuCheckItem, spaceIcons, type AppRailItem } from "@misty/ui";
import { useMistyPanelStore } from "@/features/agents";
import { PluginRuntime, pluginScope } from "@/features/plugins";
import {
  useSpaceWindowStore,
  useWorkspaceStore,
  activeLayoutView,
  type WorkspaceView,
} from "@/features/app-windows";
import { spaceArtifactsPath, spaceChatPath, useWindowSpace } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { openProjectsEvent } from "@/shared/lib/open_projects";
import { openWorkspaceRouteIn } from "./space_navigation";
import { useShellUnread } from "./StatusActions";
import {
  defaultPins,
  globalPagePath,
  globalScopeKey,
  railPins,
  useNavigationOwner,
  useStatusBarVisibility,
  type ShellMode,
} from "./shell_modes";
import { revealDestination } from "./use_shell_navigation";
import { requestWorkspace, useWorkspaceBoardButton } from "./workbench/workspaces/catalog";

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
  spaceSlot,
  mode,
  openSurface,
  side,
  onOpen,
}: {
  mode: ShellMode;
  openSurface(target: ShellMode): void;
  side: "left" | "right";
  onOpen(view: WorkspaceView): void;
  autoHide: ReturnType<typeof useRailAutoHide>;
  accountSlot?: React.ReactNode;
  spaceSlot?: React.ReactNode;
}) {
  const { account, profile, windowId } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  const pinned = railPins.useEntry(owner) ?? defaultPins;
  const status = useStatusBarVisibility();
  const collapsed = useSidebarCollapsedStore((s) => s.collapsed);
  const workbench = mode === "workbench";
  const floating = workbench && !collapsed;
  const space = useWindowSpace();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const board = useWorkspaceBoardButton();
  const scope = account && globalScopeKey(account, profile, windowId);
  const personal = !id || Boolean(space?.is_personal);
  const unread = useShellUnread();
  const chatOpen = useMistyPanelStore((s) => s.chatOpen);
  const path = useWorkspaceStore((s) => activeLayoutView(s.layout)?.route.split(/[?#]/)[0] ?? "");
  const open = (route: string, event?: Pick<MouseEvent, "ctrlKey" | "metaKey">) => {
    if (event?.ctrlKey || event?.metaKey) openWorkspaceRouteIn(route, "tab", onOpen);
    else revealDestination(route, onOpen, route !== "/home");
  };
  const workPath = globalPagePath("workbench");
  const terminalPath = globalPagePath("terminal");
  const tasksPath = globalPagePath("agent-tasks");
  const activityPath = globalPagePath("activity");
  const automationsPath = globalPagePath("automations");
  const skillsPath = globalPagePath("skills");
  const pluginsPath = globalPagePath("plugins");
  const mobilePath = globalPagePath("mobile");
  useShortcutHandler("space.open_tasks", () => open(tasksPath), true);
  useEffect(() => {
    const openTasks = () => revealDestination(tasksPath, onOpen, true);
    window.addEventListener(openProjectsEvent, openTasks);
    return () => window.removeEventListener(openProjectsEvent, openTasks);
  }, [tasksPath, onOpen]);

  const chats = personal ? "/home/friends" : spaceChatPath(id!);
  const library = space && !personal ? spaceArtifactsPath(space.id) : "/home/library";
  const inChat = personal
    ? path === "/home" || path === chats || path.startsWith("/home/messages/")
    : path === chats || path.startsWith(`/spaces/${encodeURIComponent(id!)}/voice/`);
  const inLibrary =
    path === library ||
    path.startsWith(library + "/") ||
    (personal && path === "/home/library") ||
    (!personal &&
      Boolean(id) &&
      new RegExp(`^/spaces/${encodeURIComponent(id!)}/(?:docs|slides|sheets|canvas|whiteboard)(?:/|$)`).test(
        path,
      ));

  const items: AppRailItem[] = [];
  const add = (key: string, label: string, icon: React.ReactNode, route: string) => {
    items.push({
      id: key,
      label,
      icon,
      active: path === route || path.startsWith(route + "/"),
      onSelect: (event) => open(route, event),
    });
  };

  items.push({
    id: "work",
    label: "Work",
    icon: <PanelsTopLeft />,
    active: path === workPath || path.startsWith(workPath + "/") || path === "/draft",
    onSelect: (event) => {
      if (event?.ctrlKey || event?.metaKey) open(workPath, event);
      else openSurface("workbench");
    },
  });
  items.push({
    id: "shell",
    label: "Shell",
    icon: <SquareTerminal />,
    active: path === terminalPath || /^\/spaces\/[^/]+\/terminal$/.test(path),
    onSelect: (event) => {
      if (event?.ctrlKey || event?.metaKey) open(terminalPath, event);
      else openSurface("terminal");
    },
  });
  add("tasks", "Tasks", <List />, tasksPath);
  add("activity", "Activity", <Bell />, activityPath);
  add("automations", "Automations", <CalendarClock />, automationsPath);
  add("skills", "Skills", <BookOpen />, skillsPath);
  add("plugins", "Plugins", <Blocks />, pluginsPath);
  add("mobile", "Mobile", <Smartphone />, mobilePath);

  const socialItems: AppRailItem[] = [
    {
      id: "chats",
      label: "Chats",
      icon: <MessagesSquare />,
      count: unread,
      active: inChat || (!personal && chatOpen),
      onSelect: (event) => {
        if (event?.ctrlKey || event?.metaKey) open(chats, event);
        else openSurface("humans");
      },
    },
    {
      id: "library",
      label: "Library",
      icon: <spaceIcons.artifacts />,
      active: inLibrary,
      onSelect: (event) => open(library, event),
    },
  ];

  const bottomItems: AppRailItem[] = [];
  if (workbench && !collapsed) {
    bottomItems.push({
      id: "revealCurrent",
      label: "Reveal current",
      icon: <Crosshair />,
      onSelect: () => document.querySelector<HTMLButtonElement>("[data-workbench-reveal]")?.click(),
    });
  }
  if (workbench && scope && board.scope === scope)
    bottomItems.push({
      id: "workspaceBoard",
      label: "Workspace board",
      icon: <Kanban />,
      pressed: board.open,
      onSelect: () => requestWorkspace.run(scope, { kind: "board" }),
    });

  return (
    <>
      {account && (!id || space?.id === id) && (
        <PluginRuntime scope={pluginScope(account, profile, id)} workspace={!!id} />
      )}
      <AppRail
        side={side}
        autoHide={floating && autoHide.enabled}
        onAutoHideChange={floating ? autoHide.setEnabled : undefined}
        bottomItems={bottomItems}
        space={spaceSlot}
        end={accountSlot}
        moreOptions={
          <MenuCheckItem
            label="Show status bar"
            checked={status.visible}
            onCheckedChange={status.setVisible}
          />
        }
        items={items}
        socialItems={socialItems}
        pinned={pinned}
        onPinnedChange={(next) => railPins.set(owner, next)}
      />
    </>
  );
}
