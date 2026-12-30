import type {
  WorkspacePane,
  WorkspaceView,
  WorkspaceViewHistory,
} from "@/features/app-windows/tabs/workspace_views";

/** How far back a tab remembers. */
const KEPT = 100;

function withoutHistory(view: WorkspaceView): WorkspaceView {
  if (!view.history) return view;
  const { history: _history, ...entry } = view;
  return entry;
}

function activeView(pane: WorkspacePane): WorkspaceView | undefined {
  return pane.views.find((view) => view.id === pane.activeViewId) ?? pane.views[0];
}

/** A tab's own history. A layout saved before panes had tabs kept it on the pane. */
function viewHistory(pane: WorkspacePane, view: WorkspaceView | undefined): WorkspaceViewHistory {
  if (!view) return { entries: [], index: 0 };
  const older = pane.history?.entries.every((entry) => entry.id === view.id)
    ? pane.history
    : undefined;
  const history = view.history ?? older;
  if (!history?.entries.length) return { entries: [withoutHistory(view)], index: 0 };
  const index = Math.max(0, Math.min(history.index, history.entries.length - 1));
  const entries = [...history.entries];
  entries[index] = withoutHistory(view);
  return { entries, index };
}

function withView(pane: WorkspacePane, view: WorkspaceView): WorkspacePane {
  const { history, ...rest } = pane;
  const others = history?.entries.some((entry) => entry.id !== view.id);
  return {
    ...rest,
    ...(others ? { history } : {}),
    views: pane.views.map((item) => (item.id === view.id ? view : item)),
  };
}

/** Moves one of the pane's tabs to what `view` shows, remembering where it was. */
export function pushPaneView(
  pane: WorkspacePane,
  view: WorkspaceView,
  replace = false,
): WorkspacePane {
  const current = pane.views.find((item) => item.id === view.id);
  if (!current) return pane;
  const history = viewHistory(pane, current);
  const entry = withoutHistory(view);
  const entries = replace
    ? history.entries.map((item, index) => (index === history.index ? entry : item))
    : [...history.entries.slice(0, history.index + 1), entry].slice(-KEPT);
  return withView(pane, {
    ...entry,
    history: { entries, index: replace ? history.index : entries.length - 1 },
  });
}

export function paneHistoryPosition(pane: WorkspacePane): { index: number; length: number } {
  const { entries, index } = viewHistory(pane, activeView(pane));
  return { index, length: entries.length };
}

export function traversePaneHistory(pane: WorkspacePane, delta: number): WorkspacePane | null {
  const active = activeView(pane);
  const history = viewHistory(pane, active);
  const index = history.index + delta;
  if (!active || index < 0 || index >= history.entries.length) return null;
  return withView(pane, {
    ...history.entries[index],
    id: active.id,
    history: { entries: history.entries, index },
  });
}

/** Everywhere the pane's tabs have been, oldest first within each tab. */
export function paneHistoryEntries(pane: WorkspacePane): WorkspaceView[] {
  return [
    ...(pane.history?.entries ?? []),
    ...pane.views.flatMap((view) => view.history?.entries ?? []),
  ];
}
