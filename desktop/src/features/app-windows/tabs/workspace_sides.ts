import {
  initialWorkspaceLayout,
  normalizeWorkspaceLayout,
} from "@/features/app-windows/profiles/windows";
import type { ClosedWorkspaceItem } from "./closed_workspace_items";
import { spaceWindow, useSpaceWindowStore, type SpaceWindowIdentity } from "./space_window";
import { useWorkspaceStore } from "./use_workspace_store";
import type { WorkspaceGroupKey, WorkspaceLayout } from "./workspace_views";

export type WorkspaceSide = string;
/** The side of a window without a Space, before the first one is joined. */
const noSpaceSide = "none";

export interface AsideWorkspace {
  layout: WorkspaceLayout;
  lastUsedViewByGroup: Partial<Record<WorkspaceGroupKey, string>>;
  closedItems: ClosedWorkspaceItem[];
}

export const sideOf = (identity: SpaceWindowIdentity): WorkspaceSide => identity.key;

export function emptyAsideWorkspace(): AsideWorkspace {
  return {
    layout: normalizeWorkspaceLayout(initialWorkspaceLayout()),
    lastUsedViewByGroup: {},
    closedItems: [],
  };
}

export function showWorkspaceSide(side: WorkspaceSide) {
  const state = useWorkspaceStore.getState();
  if (state.side === side) return;
  if (!state.side) {
    useWorkspaceStore.setState({ side });
    return;
  }
  // Windows had no Space before. The first one a window gets takes what the window had open.
  if (state.side === noSpaceSide && side !== noSpaceSide && !state.asides?.[side]) {
    useWorkspaceStore.setState({ side });
    return;
  }
  const asides = { ...state.asides };
  const shown = asides[side] ?? emptyAsideWorkspace();
  delete asides[side];
  asides[state.side] = {
    layout: state.layout,
    lastUsedViewByGroup: state.lastUsedViewByGroup,
    closedItems: state.closedItems,
  };
  useWorkspaceStore.setState({
    side,
    layout: shown.layout,
    lastUsedViewByGroup: shown.lastUsedViewByGroup,
    closedItems: shown.closedItems,
    asides,
  });
  window.dispatchEvent(new Event("misty:workspace-projection-applied"));
}

export function startWorkspaceSides(): () => void {
  const follow = () => showWorkspaceSide(sideOf(spaceWindow()));
  follow();
  const stopWindow = useSpaceWindowStore.subscribe((state, previous) => {
    if (state.identity !== previous.identity) follow();
  });
  const stopStore = useWorkspaceStore.subscribe((state) => {
    if (state.side !== sideOf(spaceWindow())) follow();
  });
  return () => {
    stopWindow();
    stopStore();
  };
}
