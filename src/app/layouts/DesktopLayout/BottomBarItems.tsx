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
import { ConnectionProblem, ServerStatus } from "./ServerStatusItems";
import type { BottomBarItemId } from "./bottom_bar_store";

export { BottomBarOpenContext } from "./bottom_bar_open_context";

type BarItem = {
  label: string;
  Item: ComponentType;
};

export const bottomBarItems: Record<BottomBarItemId, BarItem> = {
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
  shortcuts: {
    label: "Shortcuts",
    Item: ShortcutsButton,
  },
};
