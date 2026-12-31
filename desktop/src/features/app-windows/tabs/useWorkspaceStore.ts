import { type DockingLayout } from "@/shell/dockingLayout";
import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import {
  nativeWorkspaceRecoveryEnabled,
  workspaceStoreStorageKey,
} from "@/features/app-windows/recovery/workspaceRecoveryPlatform";
import {
  browserWorkspaceStoreVersion,
  workspaceRecoveryStorage,
} from "@/features/app-windows/recovery/workspaceRecoveryStorage";
import type {
  DockDropZone,
  DockSplitDirection,
  OpenWorkspaceSurfaceRequest,
  WorkspaceGroupKey,
  WorkspaceView,
} from "./workspaceViews";
import {
  initialWorkspaceWindow,
  type WorkspaceWindowsState,
} from "@/features/app-windows/profiles/windows";
import { type ClosedWorkspaceItem } from "./closedWorkspaceItems";
import type { AsideWorkspace, WorkspaceSide } from "./workspaceSides";
import { migrateWorkspaceStore, partialWorkspaceStore } from "./workspaceStorePersistence";
import { workspaceOpenActions } from "./workspaceOpenActions";
import { workspacePaneActions } from "@/features/app-windows/panes/workspacePaneActions";
import { workspaceTabActions } from "./workspaceTabActions";
import { workspaceViewActions } from "./workspaceViewActions";

export interface WorkspaceStore extends WorkspaceWindowsState {
  lastUsedViewByGroup: Partial<Record<WorkspaceGroupKey, string>>;
  closedItems: ClosedWorkspaceItem[];
  side?: WorkspaceSide;
  asides?: Record<WorkspaceSide, AsideWorkspace>;
  newTab: (route?: string) => WorkspaceView;
  navigatePane: (delta: number, paneId?: string) => WorkspaceView | null;
  selectTab: (id: string) => WorkspaceView | null;
  moveTab: (id: string, toIndex: number, subsetIds?: readonly string[]) => boolean;
  separateTabSplits: (id: string) => boolean;
  closeTab: (id: string) => boolean;
  keepOnePerPage: () => void;
  unpackPaneViews: () => void;
  openSurface: (request: OpenWorkspaceSurfaceRequest) => WorkspaceView;
  openSidebarDestination: (request: OpenWorkspaceSurfaceRequest) => WorkspaceView | null;
  openDestination: (request: OpenWorkspaceSurfaceRequest) => WorkspaceView;
  commitPlaceholder: (tabId: string) => void;
  addSurface: (request: OpenWorkspaceSurfaceRequest) => WorkspaceView;
  /** Opens a place as a tab of its own in its page, in `paneId` or where the page was last used. */
  addTab: (request: OpenWorkspaceSurfaceRequest) => WorkspaceView;
  renameView: (tabId: string, title: string) => void;
  updateViewRoute: (tabId: string, route: string, replace?: boolean) => void;
  focusPane: (paneId: string) => boolean;
  focusView: (tabId: string) => boolean;
  closeView: (tabId: string, paneId?: string) => boolean;
  reopenClosedView: (index?: number) => WorkspaceView | null;
  clearClosedViews: () => void;
  dockViews: (tabIds: string[], paneId: string, zone: DockDropZone, index?: number) => boolean;
  moveView: (tabId: string, paneId: string, index?: number) => boolean;
  dockView: (tabId: string, paneId: string, zone: DockDropZone, index?: number) => boolean;
  splitPane: (paneId: string, direction: DockSplitDirection, tabId?: string) => string | null;
  closePane: (paneId: string) => boolean;
  swapPanes: (firstPaneId: string, secondPaneId: string) => boolean;
  movePane: (paneId: string, direction: DockSplitDirection, targetPaneId?: string) => boolean;
  setWindowDockingLayout: (layout: DockingLayout) => void;
  updateSplitRatio: (splitId: string, ratio: number) => void;
  reset: () => void;
}

export const useWorkspaceStore = create<WorkspaceStore>()(
  persist(
    (set, get) => ({
      ...initialWorkspaceWindow(),
      lastUsedViewByGroup: {},
      closedItems: [],
      ...workspaceOpenActions(set, get),
      ...workspaceViewActions(set, get),
      ...workspaceTabActions(set, get),
      ...workspacePaneActions(set, get),
      reset: () => {
        set({
          ...initialWorkspaceWindow(),
          lastUsedViewByGroup: {},
          closedItems: [],
          dockingLayout: undefined,
          side: undefined,
          asides: undefined,
        });
      },
    }),
    {
      name: workspaceStoreStorageKey,
      version: browserWorkspaceStoreVersion,
      storage: nativeWorkspaceRecoveryEnabled()
        ? { getItem: () => null, setItem: () => {}, removeItem: () => {} }
        : createJSONStorage(() => workspaceRecoveryStorage(localStorage)),
      skipHydration: nativeWorkspaceRecoveryEnabled(),
      migrate: migrateWorkspaceStore,
      partialize: partialWorkspaceStore,
    },
  ),
);

export {
  adoptAccountWorkspace,
  liveWorkspace,
  saveAccountWorkspace,
  restoreAccountWorkspace,
  removeAccountWorkspace,
  resetWorkspaceAccountState,
} from "./workspaceAccountState";
