import { browserAvailable } from "@/shared/platform/os";
import { CalendarDays, Folder, Globe, Hammer, MessagesSquare, Waypoints } from "lucide-react";
import { AppRail, RailAudioControls, spaceIcons, type AppRailItem } from "@misty-ui/desktop";
import { useSpaceWindowStore, type WorkspaceView } from "@/features/app-windows";
import { spaceArtifactsPath } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";
import { useShellUnread } from "@/desktop/shell/DesktopLayout/bottom-bar/StatusActions";
import { NowPlayingButton } from "@/desktop/shell/DesktopLayout/bottom-bar/NowPlayingButton";
import { useBotsCount } from "@/desktop/shell/DesktopLayout/bots/botChats";
import { useWorkflowsWaiting } from "@/desktop/shell/DesktopLayout/workflows/workflowsWaiting";
import { CallAudioControls } from "@/features/voice";
import {
  globalPagePath,
  useNavigationOwner,
  useRailPins,
  useStatusBarVisibility,
  type ShellMode,
} from "./shellModes";
import { revealPage, type RailSection } from "./useShellNavigation";

const autoHideRail = createDeviceSettingMap<boolean>({
  scope: "shell.workbench-rail-auto-hide.v1",
  normalize: (value) => (typeof value === "boolean" ? value : undefined),
});

export function useRailAutoHide(_mode?: ShellMode) {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  return {
    enabled: autoHideRail.useEntry(owner) ?? false,
    setEnabled: (enabled: boolean) => autoHideRail.set(owner, enabled),
  };
}

export function FeatureRail({
  autoHide,
  accountSlot,
  callSlot,
  section = "work",
  openSurface,
  side,
  onOpen,
}: {
  section?: RailSection;
  openSurface(target: ShellMode): void;
  side: "left" | "right";
  onOpen(view: WorkspaceView): void;
  autoHide: ReturnType<typeof useRailAutoHide>;
  accountSlot?: React.ReactNode;
  callSlot?: React.ReactNode;
}) {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  const { pinned, setPinned, order, setOrder, reset } = useRailPins(owner);
  const status = useStatusBarVisibility();
  const spaceId = useSpaceWindowStore((state) => state.identity.spaceId);
  const unread = useShellUnread();
  const botsWaiting = useBotsCount();
  const workflowsWaiting = useWorkflowsWaiting().length;
  const inward = side === "left" ? "right" : "left";
  const open = (route: string) => revealPage(route, onOpen);
  const tasksPath = globalPagePath("agent-tasks");
  useShortcutHandler("space.open_tasks", () => open(tasksPath), true);
  const filesPath = globalPagePath("files");
  useShortcutHandler("app.open_files", () => open(filesPath), true);

  const buildWaiting = botsWaiting + workflowsWaiting;

  const items: AppRailItem[] = [
    {
      id: "work",
      label: "Build",
      icon: <Hammer />,
      count: buildWaiting,
      active:
        section === "work" ||
        section === "bots" ||
        section === "tasks" ||
        section === "automations",
      onSelect: () => openSurface("workbench"),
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
      id: "chats",
      label: "Social",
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
      onSelect: () => open(spaceId ? spaceArtifactsPath(spaceId) : "/library"),
    },
    {
      id: "hub",
      label: "Hub",
      icon: <Waypoints />,
      active: section === "hub",
      onSelect: () => open(globalPagePath("hub")),
    },
  ];

  const endSlot = (
    <div className="flex flex-col items-center gap-1">
      <div data-rail-control="now-playing">
        <NowPlayingButton side={inward} onOpen={onOpen} />
      </div>
      <RailAudioControls call={callSlot}>
        <CallAudioControls quiet />
      </RailAudioControls>
      {accountSlot}
    </div>
  );

  return (
    <AppRail
      side={side}
      autoHide={autoHide.enabled}
      onAutoHideChange={autoHide.setEnabled}
      end={endSlot}
      alwaysShowMore
      options={[
        {
          id: "status-bar",
          label: "Show status bar",
          checked: status.visible,
          onCheckedChange: status.setVisible,
        },
      ]}
      items={items}
      order={order}
      onOrderChange={setOrder}
      onReset={reset}
      pinned={pinned}
      onPinnedChange={setPinned}
    />
  );
}
