// Orca lib/workspace/tabs/{tab-type-cycle,workspace-tab-commands}.ts.
// MIT, Copyright (c) 2026 Lovecast Inc. Use the active window's layout only.
import {
  activeLayoutView,
  layoutTabs,
  useWorkspaceStore,
  type WorkspaceLayout,
  type WorkspaceTab,
  type WorkspaceView,
} from "@/features/app-windows";
import { useThreadStore } from "@/features/agents";
import { getNextTerminalCycleTab, type CycleTab } from "@/shared/lib/terminal_tab_cycle";
import { useShortcutHandler } from "@/features/shortcuts";

function tabType(view: WorkspaceView | null) {
  if (!view || view.placeholder) return;
  const [path, query] = view.route.split("?");
  const feature = path.replace(/^\/spaces\/[^/]+\//, "/home/").split("/")[2];
  if (feature === "workbench") {
    const params = new URLSearchParams(query);
    if (params.has("simulator")) return "simulator";
    if (params.has("botRoom")) return "botRoom";
  }
  return view.surfaceId + ":" + (feature ?? view.groupKey);
}

function visible(tab: WorkspaceTab, layout: WorkspaceLayout) {
  return (
    !tab.group ||
    tab.id === layout.activeTabId ||
    !layout.groups?.some((group) => group.id === tab.group && group.collapsed)
  );
}

export function neighborOfType(layout: WorkspaceLayout, direction: -1 | 1) {
  const type = tabType(activeLayoutView(layout));
  if (!type) return;
  const matching = layoutTabs(layout).filter(
    (tab) => visible(tab, layout) && tabType(activeLayoutView(tab)) === type,
  );
  if (matching.length <= 1) return;
  const current = matching.findIndex((tab) => tab.id === layout.activeTabId);
  if (current === -1) return;
  return matching[(current + direction + matching.length) % matching.length];
}

function terminalType(view: WorkspaceView | null): CycleTab["type"] {
  if (!view || view.placeholder) return "other";
  const [path, raw] = view.route.split("?");
  if (/^\/(home|spaces\/[^/]+)\/terminal$/.test(path)) return "terminal";
  const query = new URLSearchParams(raw);
  if (path === "/agents" && !query.has("view") && !query.has("draft")) return "agent-session";
  const match = /^\/spaces\/([^/]+)\/(ai|chat)$/.exec(path);
  if (!match) return "other";
  if (match[2] === "ai") return "agent-session";
  // Agent and human conversations share a route. Only count a currently
  // known agent channel belonging to that Space, never an arbitrary chat.
  const conversation = query.get("conversation");
  if (!conversation || query.getAll("conversation").length !== 1) return "other";
  const channels = useThreadStore.getState().channels;
  if (!Object.hasOwn(channels, conversation) || query.getAll("thread").length > 1) return "other";
  const entry = channels[conversation];
  if (
    !entry?.place.agentId ||
    entry.place.channelId !== conversation ||
    encodeURIComponent(entry.place.spaceId) !== match[1]
  )
    return "other";
  const thread = query.get("thread");
  if (thread && !entry.threads.some((item) => item.id === thread)) return "other";
  return "agent-session";
}

export function terminalNeighbor(layout: WorkspaceLayout, direction: -1 | 1) {
  const tabs = layoutTabs(layout).filter((tab) => visible(tab, layout));
  const cycle = tabs.map((tab) => {
    const view = activeLayoutView(tab.id === layout.activeTabId ? layout : tab);
    return { type: terminalType(view), id: view?.id ?? tab.id, tabId: tab.id };
  });
  const active = cycle.find((entry) => entry.tabId === layout.activeTabId);
  if (!active) return;
  const next = getNextTerminalCycleTab(cycle, active, direction);
  return next && tabs.find((tab) => tab.id === next.tabId);
}

function previousRecent(layout: WorkspaceLayout) {
  let best: WorkspaceTab | undefined;
  let last = -1;
  for (const tab of layoutTabs(layout)) {
    if (tab.id === layout.activeTabId || !visible(tab, layout)) continue;
    const view = activeLayoutView(tab);
    if (view && !view.placeholder && view.lastFocusedAt > last) {
      best = tab;
      last = view.lastFocusedAt;
    }
  }
  return best;
}

// Move one slot and stop at either end of a group. The workspace store
// updates the complete tab, including its pane layout and unsaved buffers.
export function tabMoveTarget(layout: WorkspaceLayout, direction: -1 | 1) {
  const tabs = layoutTabs(layout);
  const at = tabs.findIndex((tab) => tab.id === layout.activeTabId);
  if (at === -1) return;
  const tab = tabs[at];
  const neighbor = tabs[at + direction];
  if (!neighbor || neighbor.group !== tab.group || !visible(neighbor, layout)) return;
  return { id: tab.id, index: at + direction };
}
export function useTabNavigationCommands(open: (view: WorkspaceView | null) => void) {
  const get = useWorkspaceStore.getState;
  function visit(target?: WorkspaceTab) {
    if (!target) return false;
    open(get().selectTab(target.id));
  }
  function move(direction: -1 | 1) {
    const target = tabMoveTarget(get().layout, direction);
    if (!target) return false;
    get().moveTab(target.id, target.index);
  }
  useShortcutHandler(
    "workspace.next_terminal_tab",
    () => visit(terminalNeighbor(get().layout, 1)),
    () => !!terminalNeighbor(get().layout, 1),
  );
  useShortcutHandler(
    "workspace.previous_terminal_tab",
    () => visit(terminalNeighbor(get().layout, -1)),
    () => !!terminalNeighbor(get().layout, -1),
  );
  useShortcutHandler(
    "workspace.next_same_type",
    () => visit(neighborOfType(get().layout, 1)),
    () => !!neighborOfType(get().layout, 1),
  );
  useShortcutHandler(
    "workspace.previous_same_type",
    () => visit(neighborOfType(get().layout, -1)),
    () => !!neighborOfType(get().layout, -1),
  );
  useShortcutHandler(
    "workspace.recent_tab",
    () => visit(previousRecent(get().layout)),
    () => !!previousRecent(get().layout),
  );
  useShortcutHandler(
    "workspace.move_tab_left",
    () => move(-1),
    () => !!tabMoveTarget(get().layout, -1),
  );
  useShortcutHandler(
    "workspace.move_tab_right",
    () => move(1),
    () => !!tabMoveTarget(get().layout, 1),
  );
}
