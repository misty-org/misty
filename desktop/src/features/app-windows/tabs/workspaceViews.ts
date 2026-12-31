export type WorkspaceSurfaceId = "space" | "chats" | "work";

export type WorkspaceGroupKey = `space:${string}` | `tool:${WorkspaceSurfaceId}` | `app:${string}`;
type WorkspaceInstancePolicy = "multiple" | "single";
export type DockSplitDirection = "left" | "right" | "up" | "down";
export type DockDropZone = "center" | DockSplitDirection;

export interface WorkspaceViewHistory {
  entries: WorkspaceView[];
  index: number;
}

export interface WorkspaceView {
  placeholder?: boolean;
  fresh?: boolean;
  groupInstanceId?: string;
  id: string;
  surfaceId: WorkspaceSurfaceId;
  groupKey: WorkspaceGroupKey;
  instanceKey: string;
  title: string;
  route: string;
  sidebarVisible: boolean;
  state: unknown;
  createdAt: number;
  lastFocusedAt: number;
  /** Where this tab has been. Its entries carry no history of their own. */
  history?: WorkspaceViewHistory;
}

export interface WorkspacePane {
  type: "leaf";
  id: string;
  views: WorkspaceView[];
  activeViewId: string | null;
  /** Only in layouts saved before panes had tabs. Each tab keeps its own now. */
  history?: WorkspaceViewHistory;
}

interface WorkspaceSplit {
  type: "split";
  id: string;
  direction: "horizontal" | "vertical";
  ratio: number;
  first: WorkspaceDockNode;
  second: WorkspaceDockNode;
}

export type WorkspaceDockNode = WorkspacePane | WorkspaceSplit;

export interface WorkspaceLayout {
  root: WorkspaceDockNode;
  focusedPaneId: string;
  tabs?: WorkspaceTab[];
  activeTabId?: string;
}

export interface WorkspaceTab {
  id: string;
  title?: string;
  root: WorkspaceDockNode;
  focusedPaneId: string;
}

export interface OpenWorkspaceSurfaceRequest {
  surfaceId: WorkspaceSurfaceId;
  groupKey: WorkspaceGroupKey;
  title: string;
  route: string;
  instanceKey?: string;
  state?: unknown;
  sidebarVisible?: boolean;
  instancePolicy?: WorkspaceInstancePolicy;
  forceNew?: boolean;
  background?: boolean;
  syncExistingRoute?: boolean;
  paneId?: string;
}
export const maxWorkspacePanes = 4;
