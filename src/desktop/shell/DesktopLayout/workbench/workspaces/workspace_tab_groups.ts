import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

export const WORKBENCH_TAB_KINDS = [
  "terminal",
  "editor",
  "diff",
  "conflict-review",
  "check-details",
  "git-graph",
  "pull-request",
  "agent-session",
  "browser",
  "simulator",
  "room",
  "plugin-panel",
] as const;

export const MISTY_TAB_KINDS = [
  "doc",
  "sheet",
  "slide",
  "canvas",
  "whiteboard",
  "channel",
  "dm",
] as const;

export const WORKTREE_TAB_KINDS = [...WORKBENCH_TAB_KINDS, ...MISTY_TAB_KINDS] as const;
export type WorktreeTabKind = (typeof WORKTREE_TAB_KINDS)[number];
export type AgentTabViewMode = "chat" | "terminal";
export type TabSplitDirection = "horizontal" | "vertical";

export interface WorktreeTab {
  id: string;
  kind: WorktreeTabKind;
  title: string;
  target?: string;
  pinned?: boolean;
  preview?: boolean;
  viewMode?: AgentTabViewMode;
  lastFocusedAt: number;
}

export interface TabGroup {
  id: string;
  tabs: WorktreeTab[];
  activeTabId: string | null;
  mru: string[];
}

export type TabGroupSplit =
  | { kind: "group"; groupId: string }
  | {
      kind: "split";
      id: string;
      direction: TabSplitDirection;
      ratio: number;
      first: TabGroupSplit;
      second: TabGroupSplit;
    };

export interface TabGroupLayout {
  root: TabGroupSplit;
  groups: Record<string, TabGroup>;
  focusedGroupId: string;
}

type LayoutByWorkspace = Record<string, TabGroupLayout>;

const validKindSet = new Set<string>(WORKTREE_TAB_KINDS);

function uid(prefix: string): string {
  return `${prefix}-${typeof crypto !== "undefined" && "randomUUID" in crypto ? crypto.randomUUID() : Math.random().toString(36).slice(2, 10)}`;
}

export function createEmptyTabGroupLayout(): TabGroupLayout {
  const groupId = "group-main";
  return {
    root: { kind: "group", groupId },
    groups: { [groupId]: { id: groupId, tabs: [], activeTabId: null, mru: [] } },
    focusedGroupId: groupId,
  };
}

function clampRatio(ratio: unknown): number {
  const n = typeof ratio === "number" && Number.isFinite(ratio) ? ratio : 0.5;
  return Math.max(0.15, Math.min(0.85, n));
}

function normalizeSplit(raw: unknown, validGroups: Set<string>): TabGroupSplit | null {
  if (!raw || typeof raw !== "object") return null;
  const node = raw as Partial<TabGroupSplit>;
  if (node.kind === "group") {
    return typeof node.groupId === "string" && validGroups.has(node.groupId)
      ? { kind: "group", groupId: node.groupId }
      : null;
  }
  if (node.kind === "split") {
    const first = normalizeSplit(node.first, validGroups);
    const second = normalizeSplit(node.second, validGroups);
    if (!first && !second) return null;
    if (!first) return second;
    if (!second) return first;
    return {
      kind: "split",
      id: typeof node.id === "string" && node.id ? node.id : uid("split"),
      direction: node.direction === "vertical" ? "vertical" : "horizontal",
      ratio: clampRatio(node.ratio),
      first,
      second,
    };
  }
  return null;
}

function normalizeLayout(raw: unknown): TabGroupLayout | null {
  if (!raw || typeof raw !== "object") return null;
  const data = raw as Partial<TabGroupLayout>;
  if (!data.groups || typeof data.groups !== "object") return null;
  const groups: Record<string, TabGroup> = {};
  for (const [id, value] of Object.entries(data.groups)) {
    if (!id || !value || typeof value !== "object") continue;
    const g = value as Partial<TabGroup>;
    const tabs: WorktreeTab[] = [];
    const seen = new Set<string>();
    for (const item of Array.isArray(g.tabs) ? g.tabs : []) {
      if (
        !item ||
        typeof item !== "object" ||
        typeof item.id !== "string" ||
        !item.id ||
        seen.has(item.id) ||
        typeof item.kind !== "string" ||
        !validKindSet.has(item.kind)
      ) {
        continue;
      }
      seen.add(item.id);
      tabs.push({
        id: item.id,
        kind: item.kind as WorktreeTabKind,
        title:
          typeof item.title === "string" && item.title.trim()
            ? item.title.trim().slice(0, 120)
            : item.kind,
        ...(typeof item.target === "string" && item.target ? { target: item.target } : {}),
        ...(item.pinned === true ? { pinned: true } : {}),
        ...(item.preview === true && item.pinned !== true ? { preview: true } : {}),
        ...(item.viewMode === "chat" || item.viewMode === "terminal"
          ? { viewMode: item.viewMode }
          : {}),
        lastFocusedAt:
          typeof item.lastFocusedAt === "number" && Number.isFinite(item.lastFocusedAt)
            ? item.lastFocusedAt
            : 0,
      });
    }
    const mru = (Array.isArray(g.mru) ? g.mru : []).filter(
      (tabId): tabId is string => typeof tabId === "string" && seen.has(tabId),
    );
    const activeTabId =
      typeof g.activeTabId === "string" && seen.has(g.activeTabId)
        ? g.activeTabId
        : (mru[0] ?? tabs[0]?.id ?? null);
    groups[id] = { id, tabs, activeTabId, mru };
  }
  const groupIds = new Set(Object.keys(groups));
  if (!groupIds.size) return null;
  const root = normalizeSplit(data.root, groupIds) ?? {
    kind: "group",
    groupId: Object.keys(groups)[0]!,
  };
  const focusedGroupId =
    typeof data.focusedGroupId === "string" && groupIds.has(data.focusedGroupId)
      ? data.focusedGroupId
      : Object.keys(groups)[0]!;
  return { root, groups, focusedGroupId };
}

function normalizeMap(raw: unknown): LayoutByWorkspace | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const out: LayoutByWorkspace = {};
  for (const [workspaceId, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!workspaceId) continue;
    const layout = normalizeLayout(value);
    if (layout) out[workspaceId] = layout;
  }
  return out;
}

const storage = createDeviceSettingMap<LayoutByWorkspace>({
  scope: "shell.worktree-tab-groups.v1",
  normalize: normalizeMap,
});

export function useWorktreeTabLayout(scope: string, workspaceId: string): TabGroupLayout {
  const map = storage.useEntry(scope);
  return map?.[workspaceId] ?? createEmptyTabGroupLayout();
}

export function getWorktreeTabLayout(scope: string, workspaceId: string): TabGroupLayout {
  return storage.get(scope)?.[workspaceId] ?? createEmptyTabGroupLayout();
}

export function totalWorktreeTabs(layout: TabGroupLayout): number {
  return Object.values(layout.groups).reduce((sum, group) => sum + group.tabs.length, 0);
}

function updateLayout(
  scope: string,
  workspaceId: string,
  updater: (layout: TabGroupLayout) => TabGroupLayout,
): TabGroupLayout {
  let result = createEmptyTabGroupLayout();
  storage.set(scope, (prev) => {
    const current = prev?.[workspaceId] ?? createEmptyTabGroupLayout();
    result = updater(current);
    return { ...(prev ?? {}), [workspaceId]: result };
  });
  return result;
}

function pushMru(mru: readonly string[], tabId: string): string[] {
  return [tabId, ...mru.filter((id) => id !== tabId)];
}

function replaceGroupNode(
  node: TabGroupSplit,
  targetGroupId: string,
  replacement: TabGroupSplit,
): TabGroupSplit {
  if (node.kind === "group") {
    return node.groupId === targetGroupId ? replacement : node;
  }
  return {
    ...node,
    first: replaceGroupNode(node.first, targetGroupId, replacement),
    second: replaceGroupNode(node.second, targetGroupId, replacement),
  };
}

function removeGroupNode(node: TabGroupSplit, groupId: string): TabGroupSplit | null {
  if (node.kind === "group") {
    return node.groupId === groupId ? null : node;
  }
  const first = removeGroupNode(node.first, groupId);
  const second = removeGroupNode(node.second, groupId);
  if (!first && !second) return null;
  if (!first) return second;
  if (!second) return first;
  return { ...node, first, second };
}

function updateSplitRatioNode(node: TabGroupSplit, splitId: string, ratio: number): TabGroupSplit {
  if (node.kind === "group") return node;
  if (node.id === splitId) return { ...node, ratio: clampRatio(ratio) };
  return {
    ...node,
    first: updateSplitRatioNode(node.first, splitId, ratio),
    second: updateSplitRatioNode(node.second, splitId, ratio),
  };
}

export function openWorktreeTab(
  scope: string,
  workspaceId: string,
  draft: {
    kind: WorktreeTabKind;
    title: string;
    target?: string;
    pinned?: boolean;
    preview?: boolean;
    viewMode?: AgentTabViewMode;
  },
  options?: { groupId?: string; split?: TabSplitDirection },
): WorktreeTab {
  let created: WorktreeTab | undefined;
  updateLayout(scope, workspaceId, (layout) => {
    const now = Date.now();
    // Dedupe by kind + target when target is provided and not splitting explicitly.
    if (draft.target && !options?.split) {
      for (const group of Object.values(layout.groups)) {
        const existing = group.tabs.find((t) => t.kind === draft.kind && t.target === draft.target);
        if (existing) {
          const promoted: WorktreeTab = {
            ...existing,
            title: draft.title || existing.title,
            preview: draft.preview === false ? undefined : existing.preview,
            lastFocusedAt: now,
          };
          created = promoted;
          return {
            ...layout,
            focusedGroupId: group.id,
            groups: {
              ...layout.groups,
              [group.id]: {
                ...group,
                tabs: group.tabs.map((t) => (t.id === existing.id ? promoted : t)),
                activeTabId: existing.id,
                mru: pushMru(group.mru, existing.id),
              },
            },
          };
        }
      }
    }

    const baseGroupId =
      options?.groupId && layout.groups[options.groupId] ? options.groupId : layout.focusedGroupId;
    const tab: WorktreeTab = {
      id: uid("wtab"),
      kind: draft.kind,
      title: draft.title.trim() || draft.kind,
      ...(draft.target ? { target: draft.target } : {}),
      ...(draft.pinned ? { pinned: true } : {}),
      ...(draft.preview && !draft.pinned ? { preview: true } : {}),
      ...(draft.viewMode ? { viewMode: draft.viewMode } : {}),
      lastFocusedAt: now,
    };
    created = tab;

    if (options?.split) {
      const nextGroupId = uid("group");
      const splitNode: TabGroupSplit = {
        kind: "split",
        id: uid("split"),
        direction: options.split,
        ratio: 0.5,
        first: { kind: "group", groupId: baseGroupId },
        second: { kind: "group", groupId: nextGroupId },
      };
      return {
        root: replaceGroupNode(layout.root, baseGroupId, splitNode),
        focusedGroupId: nextGroupId,
        groups: {
          ...layout.groups,
          [nextGroupId]: { id: nextGroupId, tabs: [tab], activeTabId: tab.id, mru: [tab.id] },
        },
      };
    }

    const group = layout.groups[baseGroupId] ?? Object.values(layout.groups)[0]!;
    const tabs = tab.preview
      ? [...group.tabs.filter((t) => !t.preview), tab]
      : [...group.tabs, tab];
    return {
      ...layout,
      focusedGroupId: group.id,
      groups: {
        ...layout.groups,
        [group.id]: {
          ...group,
          tabs,
          activeTabId: tab.id,
          mru: pushMru(
            group.mru.filter((id) => tabs.some((t) => t.id === id)),
            tab.id,
          ),
        },
      },
    };
  });
  return created!;
}

export function focusWorktreeTab(
  scope: string,
  workspaceId: string,
  groupId: string,
  tabId: string,
): void {
  updateLayout(scope, workspaceId, (layout) => {
    const group = layout.groups[groupId];
    if (!group || !group.tabs.some((t) => t.id === tabId)) return layout;
    const now = Date.now();
    return {
      ...layout,
      focusedGroupId: groupId,
      groups: {
        ...layout.groups,
        [groupId]: {
          ...group,
          activeTabId: tabId,
          mru: pushMru(group.mru, tabId),
          tabs: group.tabs.map((t) => (t.id === tabId ? { ...t, lastFocusedAt: now } : t)),
        },
      },
    };
  });
}

export function closeWorktreeTab(
  scope: string,
  workspaceId: string,
  groupId: string,
  tabId: string,
): void {
  updateLayout(scope, workspaceId, (layout) => {
    const group = layout.groups[groupId];
    if (!group) return layout;
    const remaining = group.tabs.filter((t) => t.id !== tabId);
    const nextMru = group.mru.filter((id) => id !== tabId);
    if (remaining.length === 0 && Object.keys(layout.groups).length > 1) {
      const nextGroups = { ...layout.groups };
      delete nextGroups[groupId];
      const nextRoot = removeGroupNode(layout.root, groupId);
      const fallbackGroupId = Object.keys(nextGroups)[0]!;
      return {
        root: nextRoot ?? { kind: "group", groupId: fallbackGroupId },
        groups: nextGroups,
        focusedGroupId: layout.focusedGroupId === groupId ? fallbackGroupId : layout.focusedGroupId,
      };
    }
    const nextActive =
      group.activeTabId === tabId ? (nextMru[0] ?? remaining[0]?.id ?? null) : group.activeTabId;
    return {
      ...layout,
      groups: {
        ...layout.groups,
        [groupId]: { ...group, tabs: remaining, activeTabId: nextActive, mru: nextMru },
      },
    };
  });
}

export function togglePinWorktreeTab(
  scope: string,
  workspaceId: string,
  groupId: string,
  tabId: string,
): void {
  updateLayout(scope, workspaceId, (layout) => {
    const group = layout.groups[groupId];
    if (!group) return layout;
    const tabs = group.tabs.map((t) =>
      t.id === tabId ? { ...t, pinned: !t.pinned, preview: undefined } : t,
    );
    tabs.sort((a, b) => Number(Boolean(b.pinned)) - Number(Boolean(a.pinned)));
    return {
      ...layout,
      groups: { ...layout.groups, [groupId]: { ...group, tabs } },
    };
  });
}

export function setWorktreeTabViewMode(
  scope: string,
  workspaceId: string,
  groupId: string,
  tabId: string,
  viewMode: AgentTabViewMode,
): void {
  updateLayout(scope, workspaceId, (layout) => {
    const group = layout.groups[groupId];
    if (!group) return layout;
    return {
      ...layout,
      groups: {
        ...layout.groups,
        [groupId]: {
          ...group,
          tabs: group.tabs.map((t) => (t.id === tabId ? { ...t, viewMode } : t)),
        },
      },
    };
  });
}

export function setWorktreeTabTarget(
  scope: string,
  workspaceId: string,
  groupId: string,
  tabId: string,
  target: string | undefined,
  title?: string,
): void {
  updateLayout(scope, workspaceId, (layout) => {
    const group = layout.groups[groupId];
    if (!group) return layout;
    const clean = target?.trim();
    return {
      ...layout,
      groups: {
        ...layout.groups,
        [groupId]: {
          ...group,
          tabs: group.tabs.map((t) => {
            if (t.id !== tabId) return t;
            const next: WorktreeTab = {
              ...t,
              title: title?.trim() || t.title,
            };
            if (clean) next.target = clean;
            else delete next.target;
            return next;
          }),
        },
      },
    };
  });
}

export function splitWorktreeGroup(
  scope: string,
  workspaceId: string,
  groupId: string,
  direction: TabSplitDirection,
  tabId?: string,
): string | null {
  let nextGroupId: string | null = null;
  updateLayout(scope, workspaceId, (layout) => {
    const group = layout.groups[groupId];
    if (!group) return layout;
    const moved = tabId
      ? group.tabs.find((t) => t.id === tabId)
      : (group.tabs.find((t) => t.id === group.activeTabId) ?? group.tabs[0]);
    if (!moved) return layout;
    nextGroupId = uid("group");
    const remaining = group.tabs.filter((t) => t.id !== moved.id);
    const remainingMru = group.mru.filter((id) => id !== moved.id);
    const splitNode: TabGroupSplit = {
      kind: "split",
      id: uid("split"),
      direction,
      ratio: 0.5,
      first: { kind: "group", groupId },
      second: { kind: "group", groupId: nextGroupId },
    };
    return {
      root: replaceGroupNode(layout.root, groupId, splitNode),
      focusedGroupId: nextGroupId,
      groups: {
        ...layout.groups,
        [groupId]: {
          ...group,
          tabs: remaining,
          activeTabId: remainingMru[0] ?? remaining[0]?.id ?? null,
          mru: remainingMru,
        },
        [nextGroupId]: {
          id: nextGroupId,
          tabs: [moved],
          activeTabId: moved.id,
          mru: [moved.id],
        },
      },
    };
  });
  return nextGroupId;
}

export function moveWorktreeTab(
  scope: string,
  workspaceId: string,
  fromGroupId: string,
  tabId: string,
  toGroupId: string,
): void {
  if (fromGroupId === toGroupId) return;
  updateLayout(scope, workspaceId, (layout) => {
    const source = layout.groups[fromGroupId];
    const target = layout.groups[toGroupId];
    if (!source || !target) return layout;
    const moved = source.tabs.find((t) => t.id === tabId);
    if (!moved) return layout;
    const nextSourceTabs = source.tabs.filter((t) => t.id !== tabId);
    const nextSourceMru = source.mru.filter((id) => id !== tabId);
    const nextTargetTabs = [...target.tabs, moved];
    const nextGroups: Record<string, TabGroup> = {
      ...layout.groups,
      [toGroupId]: {
        ...target,
        tabs: nextTargetTabs,
        activeTabId: moved.id,
        mru: pushMru(target.mru, moved.id),
      },
    };
    let nextRoot = layout.root;
    if (nextSourceTabs.length === 0 && Object.keys(nextGroups).length > 1) {
      delete nextGroups[fromGroupId];
      nextRoot = removeGroupNode(layout.root, fromGroupId) ?? { kind: "group", groupId: toGroupId };
    } else {
      nextGroups[fromGroupId] = {
        ...source,
        tabs: nextSourceTabs,
        activeTabId: nextSourceMru[0] ?? nextSourceTabs[0]?.id ?? null,
        mru: nextSourceMru,
      };
    }
    return { root: nextRoot, groups: nextGroups, focusedGroupId: toGroupId };
  });
}

export function resizeWorktreeSplit(
  scope: string,
  workspaceId: string,
  splitId: string,
  ratio: number,
): void {
  updateLayout(scope, workspaceId, (layout) => ({
    ...layout,
    root: updateSplitRatioNode(layout.root, splitId, ratio),
  }));
}
