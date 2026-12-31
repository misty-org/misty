import { layoutTabs } from "@/features/app-windows/panes/layoutTabs";
import type { WorkspaceLayout } from "./workspaceViews";
import type { WorkspaceStore } from "./useWorkspaceStore";
import {
  initialWorkspaceLayout,
  initialWorkspaceWindow,
  normalizeWorkspaceLayout,
} from "@/features/app-windows/profiles/windows";
import {
  knownWorkspacePane,
  knownWorkspaceTab,
  knownWorkspaceView,
  withKnownWorkspaceViews,
} from "@/features/app-windows/recovery/knownWorkspaceViews";
import type { ClosedWorkspaceItem } from "./closedWorkspaceItems";
import { currentWindowId } from "@/features/app-windows/profiles/profileWindow";
import { browserWorkspaceStoreVersion } from "@/features/app-windows/recovery/workspaceRecoveryStorage";
import type { AsideWorkspace } from "./workspaceSides";

const knownLayout = (layout: WorkspaceLayout) =>
  normalizeWorkspaceLayout(withKnownWorkspaceViews(layout));

function knownClosedItems(value: unknown): ClosedWorkspaceItem[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((closed: ClosedWorkspaceItem | null) => {
    if (!closed || typeof closed !== "object") return [];
    const view = knownWorkspaceView(closed.view);
    if (!view) return [];
    const { tab: closedTab, pane: closedPane, ...rest } = closed;
    const tab = closedTab ? knownWorkspaceTab(closedTab) : null;
    if (closedTab && !tab) return [];
    const pane = closedPane ? knownWorkspacePane(closedPane) : undefined;
    return [
      {
        ...rest,
        view,
        ...(pane ? { pane } : {}),
        ...(tab
          ? { tab: layoutTabs(knownLayout({ ...tab, tabs: [tab], activeTabId: tab.id }))[0] }
          : {}),
      },
    ];
  });
}

const knownSideKey = (value: unknown): value is string =>
  typeof value === "string" && /^[A-Za-z0-9_-]{1,100}$/.test(value);

function knownAsides(value: unknown): Record<string, AsideWorkspace> | undefined {
  if (!value || typeof value !== "object") return undefined;
  const asides = Object.entries(value as Record<string, unknown>).flatMap(([key, aside]) => {
    const known = knownSideKey(key) ? knownAside(aside) : undefined;
    return known ? [[key, known] as const] : [];
  });
  return asides.length ? Object.fromEntries(asides) : undefined;
}

function knownAside(value: unknown): AsideWorkspace | undefined {
  const aside = value as Partial<AsideWorkspace> | null | undefined;
  if (!aside || typeof aside !== "object" || !aside.layout) return undefined;
  return {
    layout: knownLayout(aside.layout),
    lastUsedViewByGroup:
      aside.lastUsedViewByGroup && typeof aside.lastUsedViewByGroup === "object"
        ? aside.lastUsedViewByGroup
        : {},
    closedItems: knownClosedItems(aside.closedItems),
  };
}

export function migrateWorkspaceStore(persisted: unknown, version: number): WorkspaceStore {
  const state = persisted as Partial<WorkspaceStore> | null | undefined;
  if (version < browserWorkspaceStoreVersion || !state || typeof state !== "object") {
    const fresh: Partial<WorkspaceStore> = {
      ...initialWorkspaceWindow(),
      lastUsedViewByGroup: {},
      closedItems: [],
    };
    return fresh as WorkspaceStore;
  }
  return {
    ...state,
    layout: knownLayout(state.layout ?? initialWorkspaceLayout()),
    activeWindowId: currentWindowId(),
    closedItems: knownClosedItems(state.closedItems),
    side: knownSideKey(state.side) ? state.side : undefined,
    asides: knownAsides(state.asides),
  } as WorkspaceStore;
}

export function partialWorkspaceStore(state: WorkspaceStore): Partial<WorkspaceStore> {
  return {
    layout: state.layout,
    activeWindowId: state.activeWindowId,
    dockingLayout: state.dockingLayout,
    lastUsedViewByGroup: state.lastUsedViewByGroup,
    closedItems: state.closedItems,
    side: state.side,
    asides: state.asides,
  };
}
