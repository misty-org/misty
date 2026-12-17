import { useEffect } from "react";
import {
  Bell,
  BookOpen,
  Blocks,
  Crosshair,
  Kanban,
  List,
  CalendarClock,
  MessagesSquare,
  PanelsTopLeft,
  SquareTerminal,
  Waypoints,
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
import {
  spaceAgentsPath,
  spaceArtifactsPath,
  spaceChatPath,
  spaceHubPath,
  spaceTasksPath,
  useWindowSpace,
} from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { openProjectsEvent } from "@/shared/lib/open_projects";
import { openWorkspaceRouteIn } from "./space_navigation";
import { useShellUnread } from "./StatusActions";
import {
  defaultPins,
  localPagePath,
  navigationKey,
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
  switchMode,
  side,
  onOpen,
}: {
  mode: ShellMode;
  switchMode(mode: ShellMode): void;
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
  const scope = account && navigationKey(account, profile, windowId, id);
  const personal = !id || Boolean(space?.is_personal);
  const unread = useShellUnread();
  const chatOpen = useMistyPanelStore((s) => s.chatOpen);
  const path = useWorkspaceStore((s) => activeLayoutView(s.layout)?.route.split(/[?#]/)[0] ?? "");
  const open = (route: string, event?: Pick<MouseEvent, "ctrlKey" | "metaKey">) => {
    if (event?.ctrlKey || event?.metaKey) openWorkspaceRouteIn(route, "tab", onOpen);
    else revealDestination(route, onOpen, route !== "/home");
  };
  const projects = space ? spaceTasksPath(space.id) : null;
  useShortcutHandler(
    "space.open_tasks",
    () => {
      if (projects) open(projects);
    },
    Boolean(projects),
  );
  useEffect(() => {
    if (!projects) return;
    const openProjects = () => revealDestination(projects, onOpen, true);
    window.addEventListener(openProjectsEvent, openProjects);
    return () => window.removeEventListener(openProjectsEvent, openProjects);
  }, [projects, onOpen]);
  const workbenchPath = localPagePath(id, "workbench");
  const terminalPath = localPagePath(id, "terminal");
  const chats = personal ? "/home/friends" : spaceChatPath(id!);
  const inChat = personal
    ? path === "/home" || path === chats || path.startsWith("/home/messages/")
    : path === chats || path.startsWith(`/spaces/${encodeURIComponent(id!)}/voice/`);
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
  if (!id || space) {
    items.push({
      id: "studio",
      label: "Studio",
      icon: <PanelsTopLeft />,
      active:
        path === workbenchPath ||
        path.startsWith(workbenchPath + "/") ||
        path === "/draft",
      onSelect: (event) => {
        if (event?.ctrlKey || event?.metaKey) open(workbenchPath, event);
        else if (mode !== "workbench") switchMode("workbench");
        else open(workbenchPath);
      },
    });
    items.push({
      id: "chats",
      label: "Chats",
      icon: <MessagesSquare />,
      count: unread,
      active: inChat || (!personal && chatOpen),
      onSelect: (event) => {
        if (event?.ctrlKey || event?.metaKey) open(chats, event);
        else if (mode !== "humans") switchMode("humans");
        else open(chats);
      },
    });
    items.push({
      id: "shell",
      label: "Shell",
      icon: <SquareTerminal />,
      active: path === terminalPath,
      onSelect: (event) => {
        if (event?.ctrlKey || event?.metaKey) open(terminalPath, event);
        else if (mode !== "terminal") switchMode("terminal");
        else open(terminalPath);
      },
    });
    if (projects) add("projects", "Projects", <spaceIcons.projects />, projects);
    add(
      "library",
      "Library",
      <spaceIcons.artifacts />,
      space && !personal ? spaceArtifactsPath(space.id) : "/home/library",
    );
    add("activity", "Activity", <Bell />, localPagePath(id, "activity"));
    if (space) {
      add("agent-tasks", "Tasks", <List />, localPagePath(id, "agent-tasks"));
      add("automations", "Automations", <CalendarClock />, localPagePath(id, "automations"));
    }
    add("skills", "Skills", <BookOpen />, localPagePath(id, "skills"));
    add("plugins", "Plugins", <Blocks />, localPagePath(id, "plugins"));
    if (space) add("hub", "Hub", <Waypoints />, spaceHubPath(space.id));
    add(
      "agents",
      "Agents",
      <spaceIcons.agents />,
      personal ? "/home/agents" : spaceAgentsPath(id!),
    );
  }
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
        pinned={pinned}
        onPinnedChange={(next) => railPins.set(owner, next)}
      />
    </>
  );
}
