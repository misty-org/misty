import { useSyncExternalStore } from "react";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import {
  currentWorkspaceSession,
  leaveWorkspaceSession,
  readSavedSession,
  showWorkspaceSession,
  type WorkspaceSession,
} from "./workspace_session_view";

/** How many quadrants a workspace's chat area splits into at most. */
export const MOST_DOCK_PANELS = 4;

export interface DockPanel {
  id: string;
  /**
   * What the panel shows while another panel has the focus. The focused panel shows the
   * workspace's own session instead, so everything that opens a chat opens it there.
   */
  session?: WorkspaceSession;
}

/** The panels a workspace's chats are docked in, left to right, and the one last worked in. */
export interface WorkspaceDock {
  panels: readonly DockPanel[];
  focused: number;
}

const alone: WorkspaceDock = { panels: [{ id: "panel" }], focused: 0 };

type DockByWorkspace = Record<string, WorkspaceDock>;

function readDock(value: unknown): WorkspaceDock | undefined {
  const dock = value as Partial<WorkspaceDock> | null;
  if (!dock || !Array.isArray(dock.panels)) return undefined;
  const panels: DockPanel[] = [];
  for (const raw of dock.panels.slice(0, MOST_DOCK_PANELS) as Partial<DockPanel>[]) {
    if (!raw || typeof raw.id !== "string" || !raw.id) continue;
    if (panels.some((panel) => panel.id === raw.id)) continue;
    const session = readSavedSession(raw.session);
    panels.push({ id: raw.id, ...(session ? { session } : {}) });
  }
  if (!panels.length) return undefined;
  const focused = typeof dock.focused === "number" ? Math.trunc(dock.focused) : 0;
  return { panels, focused: Math.min(Math.max(focused, 0), panels.length - 1) };
}

function normalize(raw: unknown): DockByWorkspace | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const kept: DockByWorkspace = {};
  for (const [workspace, value] of Object.entries(raw as Record<string, unknown>)) {
    const dock = workspace ? readDock(value) : undefined;
    if (dock) kept[workspace] = dock;
  }
  return kept;
}

const docks = createDeviceSettingMap<DockByWorkspace>({
  scope: "shell.workspace-dock.v1",
  normalize,
});

const read = (scope: string, workspace: string) => docks.get(scope)?.[workspace] ?? alone;

const write = (scope: string, workspace: string, dock: WorkspaceDock) =>
  docks.set(scope, (current) => ({ ...current, [workspace]: dock }));

export const useWorkspaceDock = (scope: string, workspace: string) =>
  useSyncExternalStore(docks.subscribe, () => read(scope, workspace));

const newPanelId = () =>
  `panel:${Date.now().toString(36)}:${Math.random().toString(36).slice(2, 8)}`;

/** The panels with the focused one remembering what it shows, as it must before the focus moves. */
function settled(scope: string, workspace: string, dock: WorkspaceDock): DockPanel[] {
  const showing = currentWorkspaceSession(scope, workspace);
  return dock.panels.map((panel, index) => {
    if (index !== dock.focused) return panel;
    const { session: _before, ...rest } = panel;
    return showing ? { ...rest, session: showing } : rest;
  });
}

/** Makes the workspace show what a panel holds, now that the panel has the focus. */
function show(scope: string, workspace: string, session: WorkspaceSession | undefined) {
  if (session) showWorkspaceSession(scope, workspace, session);
  else leaveWorkspaceSession(scope, workspace, true);
}

/** Moves the focus to a quadrant. The bar, the Toolkit and the sidebar follow the chat in it. */
export function focusDockPanel(scope: string, workspace: string, index: number) {
  const dock = read(scope, workspace);
  if (index === dock.focused || !dock.panels[index]) return;
  let panels = settled(scope, workspace, dock);
  let focused = index;
  // A quadrant left with no chat open in it has no reason to stay.
  if (!panels[dock.focused]!.session) {
    panels = panels.filter((_panel, at) => at !== dock.focused);
    if (dock.focused < index) focused -= 1;
  }
  write(scope, workspace, { panels, focused });
  show(scope, workspace, panels[focused]!.session);
}

/**
 * Splits the chat area: a new quadrant opens after the focused one and takes the focus. With a
 * session it shows that chat. Without one it is empty, showing the workspace's new-chat page, so a
 * chat or an agent's terminal can be opened in it. A focused quadrant that is already empty takes
 * the chat itself instead of making room for another. False when nothing was opened.
 */
export function dockPanel(scope: string, workspace: string, session?: WorkspaceSession): boolean {
  const dock = read(scope, workspace);
  const panels = settled(scope, workspace, dock);
  if (!panels[dock.focused]!.session) {
    if (session) show(scope, workspace, session);
    return Boolean(session);
  }
  if (panels.length >= MOST_DOCK_PANELS) return false;
  panels.splice(dock.focused + 1, 0, { id: newPanelId(), ...(session ? { session } : {}) });
  write(scope, workspace, { panels, focused: dock.focused + 1 });
  show(scope, workspace, session);
  return true;
}

/** Takes a quadrant away. The chat in it keeps running and stays in the tabs. */
export function closeDockPanel(scope: string, workspace: string, index: number) {
  const dock = read(scope, workspace);
  if (dock.panels.length < 2 || !dock.panels[index]) return;
  const panels = settled(scope, workspace, dock).filter((_panel, at) => at !== index);
  if (index !== dock.focused) {
    write(scope, workspace, { panels, focused: dock.focused - (index < dock.focused ? 1 : 0) });
    return;
  }
  const focused = Math.min(index, panels.length - 1);
  write(scope, workspace, { panels, focused });
  show(scope, workspace, panels[focused]!.session);
}
