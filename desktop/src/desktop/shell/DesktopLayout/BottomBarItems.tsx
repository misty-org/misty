import type { ComponentType } from "react";
import { SpacePresence } from "@/features/spaces";
import {
  AgentPermissionsButton,
  PageAgentSidebarButton,
  SearchButton,
  ShortcutsButton,
  SidebarButton,
  ThemeButton,
  ZoomLevel,
} from "./BottomBarButtons";
import { KeepAwakeStatus, MachinesStatus } from "./ConnectionStatus";
import { ResourceStatus } from "./HostStatus";
import { StatusAttention } from "./StatusAttention";
import { StatusUsage } from "./StatusUsage";
import { GitBlameStatus } from "./GitBlameStatus";
import { ConnectionProblem } from "./ServerStatusItems";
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
  machines: { label: "Computers", Item: MachinesStatus },
  attention: { label: "Updates and agent activity", Item: StatusAttention },
  permissions: { label: "Agent permissions", Item: AgentPermissionsButton },
  agents: { label: "Page agent", Item: PageAgentSidebarButton },
  connection: {
    label: "Connection problems",
    Item: ConnectionProblem,
  },
  presence: {
    label: "Who's here",
    Item: SpacePresence,
  },
  search: {
    label: "Search",
    Item: SearchButton,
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
