import { useRef, useState } from "react";
import { browserAvailable } from "@/shared/platform/os";
import {
  Bot,
  Building2,
  CalendarClock,
  CalendarDays,
  Folder,
  Globe,
  Hammer,
  Inbox,
  MessagesSquare,
  PanelsTopLeft,
  Search,
  Waypoints,
} from "lucide-react";
import { AppRail, RailAudioControls, spaceIcons, type AppRailItem } from "@misty/ui";
import { useSpaceWindowStore, type WorkspaceView } from "@/features/app-windows";
import { spaceArtifactsPath } from "@/features/spaces";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useShellUnread } from "@/desktop/shell/DesktopLayout/bottom-bar/StatusActions";
import { NowPlayingButton } from "@/desktop/shell/DesktopLayout/bottom-bar/NowPlayingButton";
import { useBotsCount } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import { InboxPopoverHost, useInboxState } from "@/desktop/shell/DesktopLayout/inbox/InboxButton";
import { useSearchDialog } from "@/desktop/shell/DesktopLayout/search/search_store";
import { useWorkflowsWaiting } from "@/desktop/shell/DesktopLayout/workflows/workflows_waiting";
import { CallAudioControls } from "@/features/voice";
import {
  globalPagePath,
  useNavigationOwner,
  useRailPins,
  useStatusBarVisibility,
  type ShellMode,
} from "./shell_modes";
import { revealPage, type RailSection } from "./use_shell_navigation";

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
  const inbox = useInboxState();
  const [inboxOpen, setInboxOpen] = useState(false);
  const inboxAnchorRef = useRef<{ getBoundingClientRect(): DOMRect }>({
    getBoundingClientRect: () =>
      (
        document.querySelector('[data-app-rail-item="inbox"]') ??
        document.querySelector('[data-app-rail-item="more"]') ??
        document.body
      ).getBoundingClientRect(),
  });
  const searchShortcut = useShortcutLabel("app.command_palette");
  const inward = side === "left" ? "right" : "left";
  const open = (route: string) => revealPage(route, onOpen);
  const tasksPath = globalPagePath("agent-tasks");
  useShortcutHandler("space.open_tasks", () => open(tasksPath), true);
  const filesPath = globalPagePath("files");
  useShortcutHandler("app.open_files", () => open(filesPath), true);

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
      id: "office",
      label: "Office",
      icon: <Building2 />,
      active: section === "office",
      onSelect: () => open(globalPagePath("office")),
    },
    {
      id: "automations",
      label: "Automations",
      icon: <CalendarClock />,
      count: workflowsWaiting,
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
      label: "Tasks",
      icon: <PanelsTopLeft />,
      active: section === "tasks",
      onSelect: () => open(tasksPath),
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
      id: "search",
      label: "Search",
      icon: <Search />,
      shortcut: searchShortcut,
      onSelect: () => useSearchDialog.getState().setOpen(true),
    },
    {
      id: "inbox",
      label: "Inbox",
      icon: <Inbox />,
      count: inbox.count,
      pressed: inboxOpen,
      onSelect: () => setInboxOpen((prev) => !prev),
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
    <>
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
      <InboxPopoverHost
        open={inboxOpen}
        onOpenChange={setInboxOpen}
        side={side}
        anchorRef={inboxAnchorRef}
        live={inbox.live}
        updateNotice={inbox.updateNotice}
      />
    </>
  );
}
