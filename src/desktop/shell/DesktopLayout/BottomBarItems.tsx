import type { ComponentType } from "react";
import { SpaceBarMenu, SpacePresence } from "@/features/spaces";
import {
  MistyPanelButton,
  NewTabButton,
  SearchButton,
  ShortcutsButton,
  SidebarButton,
  ThemeButton,
  ZoomLevel,
} from "./BottomBarButtons";
import { KeepAwakeStatus, MachinesStatus } from "./ConnectionStatus";
import { ResourceStatus, PortsStatus } from "./HostStatus";
import { FloatingTerminalStatus } from "./FloatingTerminalStatus";
import { StatusAttention } from "./StatusAttention";
import { StatusUsage } from "./StatusUsage";
import { GitBlameStatus } from "./GitBlameStatus";
import { ActivityStatus, TerminalStatus } from "./StatusActions";
import { ConnectionProblem, ServerStatus } from "./ServerStatusItems";
import type { BottomBarItemId } from "./bottom_bar_store";

export { BottomBarOpenContext } from "./bottom_bar_open_context";

type BarItem = {
  label: string;
  Item: ComponentType;
};

export const bottomBarItems: Record<BottomBarItemId, BarItem> = {
  usage: { label: "Agent usage", Item: StatusUsage },
  awake: { label: "Keep awake", Item: KeepAwakeStatus },
  blame: { label: "Git blame", Item: GitBlameStatus },
  resources: { label: "Resource usage", Item: ResourceStatus },
  ports: { label: "Ports", Item: PortsStatus },
  machines: { label: "Computers", Item: MachinesStatus },
  floating: { label: "Floating terminal", Item: FloatingTerminalStatus },
  attention: { label: "Updates and agent activity", Item: StatusAttention },
  server: {
    label: "Server",
    Item: ServerStatus,
  },
  connection: {
    label: "Connection problems",
    Item: ConnectionProblem,
  },
  space: {
    label: "Space",
    Item: SpaceBarMenu,
  },
  presence: {
    label: "Who's here",
    Item: SpacePresence,
  },
  newTab: {
    label: "New tab",
    Item: NewTabButton,
  },
  search: {
    label: "Search",
    Item: SearchButton,
  },
  mistyPanel: {
    label: "Misty panel",
    Item: MistyPanelButton,
  },
  sidebar: {
    label: "Sidebar",
    Item: SidebarButton,
  },
  theme: {
    label: "Theme",
    Item: ThemeButton,
  },
  zoom: {
    label: "Zoom",
    Item: ZoomLevel,
  },
  terminal: {
    label: "Terminal switcher",
    Item: TerminalStatus,
  },
  activity: {
    label: "Activity",
    Item: ActivityStatus,
  },
  shortcuts: {
    label: "Shortcuts",
    Item: ShortcutsButton,
  },
};
