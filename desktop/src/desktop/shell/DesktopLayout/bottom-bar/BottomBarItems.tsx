import type { ComponentType } from "react";
import { SpacePresence } from "@/features/spaces";
import {
  AgentPermissionsButton,
  BuddyPanelButton,
  ShortcutsButton,
  SidebarButton,
  ThemeButton,
  ZoomLevel,
} from "./BottomBarButtons";
import { KeepAwakeStatus, MachinesStatus } from "./ConnectionStatus";
import { ResourceStatus } from "./HostStatus";
import { StatusUsage } from "./StatusUsage";
import { ConnectionProblem } from "./ServerStatusItems";
import type { BottomBarItemId } from "./bottom_bar_store";
import { FlatActivityStrip } from "@/desktop/shell/DesktopLayout/navbar/FlatActivityStrip";

export { BottomBarOpenContext } from "./bottom_bar_open_context";

type BarItem = {
  label: string;
  Item: ComponentType;
};

export const bottomBarItems: Record<BottomBarItemId, BarItem> = {
  usage: { label: "Agent usage", Item: StatusUsage },
  awake: { label: "Keep awake", Item: KeepAwakeStatus },
  resources: { label: "Resource usage", Item: ResourceStatus },
  machines: { label: "Computers", Item: MachinesStatus },
  attention: { label: "Agent activity", Item: FlatActivityStrip },
  permissions: { label: "Agent permissions", Item: AgentPermissionsButton },
  agents: { label: "Buddy", Item: BuddyPanelButton },
  connection: {
    label: "Connection problems",
    Item: ConnectionProblem,
  },
  presence: {
    label: "Who's here",
    Item: SpacePresence,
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
  shortcuts: {
    label: "Shortcuts",
    Item: ShortcutsButton,
  },
};
