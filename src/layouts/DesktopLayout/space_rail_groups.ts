import { createDeviceSetting } from "@/shared/lib/device_setting";

export interface SpaceRailGroupDef {
  id: string;
  name: string;
  spaceIds: string[];
  expanded: boolean;
}

export interface SpaceRailGroupsState {
  groups: SpaceRailGroupDef[];
  order: string[];
}

export const spaceEntryKey = (spaceId: string) => `space:${spaceId}`;
export const groupEntryKey = (groupId: string) => `group:${groupId}`;

function normalizeGroup(raw: unknown): SpaceRailGroupDef | null {
  if (!raw || typeof raw !== "object") return null;
  const item = raw as Partial<SpaceRailGroupDef>;
  if (typeof item.id !== "string" || !item.id) return null;
  const spaceIds = Array.isArray(item.spaceIds)
    ? Array.from(
        new Set(item.spaceIds.filter((id): id is string => typeof id === "string" && id !== "")),
      )
    : [];
  if (!spaceIds.length) return null;
  return {
    id: item.id,
    name: typeof item.name === "string" && item.name.trim() ? item.name.trim() : "Group",
    spaceIds,
    expanded: item.expanded === true,
  };
}

export const useSpaceRailGroups = createDeviceSetting<SpaceRailGroupsState>({
  scope: "space-rail-groups",
  defaults: { groups: [], order: [] },
  normalize: (stored) => {
    const raw = (
      stored && typeof stored === "object" ? stored : {}
    ) as Partial<SpaceRailGroupsState>;
    const groups = Array.isArray(raw.groups)
      ? raw.groups.map(normalizeGroup).filter((g): g is SpaceRailGroupDef => g !== null)
      : [];
    const order = Array.isArray(raw.order)
      ? Array.from(
          new Set(raw.order.filter((key): key is string => typeof key === "string" && key !== "")),
        )
      : [];
    return { groups, order };
  },
});

const updateState = (fn: (state: SpaceRailGroupsState) => SpaceRailGroupsState) =>
  useSpaceRailGroups.getState().set(fn);

function withoutSpaces(groups: SpaceRailGroupDef[], ids: Set<string>): SpaceRailGroupDef[] {
  return groups
    .map((group) => ({
      ...group,
      spaceIds: group.spaceIds.filter((id) => !ids.has(id)),
    }))
    .filter((group) => group.spaceIds.length > 0);
}

function insertKey(
  order: string[],
  movingKey: string,
  targetKey: string,
  position: "before" | "after",
  visibleKeys: string[],
): string[] {
  const base = Array.from(new Set([...order, ...visibleKeys])).filter((key) => key !== movingKey);
  const idx = base.indexOf(targetKey);
  if (idx < 0) return [...base, movingKey];
  const at = position === "before" ? idx : idx + 1;
  return [...base.slice(0, at), movingKey, ...base.slice(at)];
}

export function createSpaceGroup(
  spaceIds: string[],
  name = "Group",
  visibleKeys: string[] = [],
): string {
  const unique = Array.from(new Set(spaceIds.filter(Boolean)));
  if (!unique.length) return "";
  const id = `group-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
  const remove = new Set(unique);
  const anchorKey = spaceEntryKey(unique[0]);
  updateState((state) => {
    const groups = [
      ...withoutSpaces(state.groups, remove),
      { id, name: name.trim() || "Group", spaceIds: unique, expanded: true },
    ];
    const base = Array.from(new Set([...state.order, ...visibleKeys]));
    const at = base.indexOf(anchorKey);
    const cleaned = base.filter((key) => !unique.some((sid) => spaceEntryKey(sid) === key));
    const gKey = groupEntryKey(id);
    const order =
      at >= 0
        ? [
            ...cleaned.slice(0, Math.min(at, cleaned.length)),
            gKey,
            ...cleaned.slice(Math.min(at, cleaned.length)),
          ]
        : [...cleaned, gKey];
    return { groups, order };
  });
  return id;
}

export function addSpaceToGroup(groupId: string, spaceId: string): void {
  if (!groupId || !spaceId) return;
  updateState((state) => {
    const cleaned = withoutSpaces(state.groups, new Set([spaceId]));
    const groups = cleaned.map((group) =>
      group.id === groupId ? { ...group, spaceIds: [...group.spaceIds, spaceId] } : group,
    );
    const order = state.order.filter((key) => key !== spaceEntryKey(spaceId));
    return { groups, order };
  });
}

export function removeSpaceFromGroup(
  spaceId: string,
  targetKey?: string,
  position: "before" | "after" = "after",
  visibleKeys: string[] = [],
): void {
  if (!spaceId) return;
  updateState((state) => {
    const groups = withoutSpaces(state.groups, new Set([spaceId]));
    const aliveGroups = new Set(groups.map((g) => groupEntryKey(g.id)));
    const cleanedOrder = state.order.filter(
      (key) => !key.startsWith("group:") || aliveGroups.has(key),
    );
    const sKey = spaceEntryKey(spaceId);
    const order = targetKey
      ? insertKey(cleanedOrder, sKey, targetKey, position, visibleKeys)
      : [...cleanedOrder.filter((key) => key !== sKey), sKey];
    return { groups, order };
  });
}

export function moveRailEntry(
  sourceKey: string,
  targetKey: string,
  position: "before" | "after",
  visibleKeys: string[],
): void {
  if (!sourceKey || !targetKey || sourceKey === targetKey) return;
  updateState((state) => {
    let groups = state.groups;
    if (sourceKey.startsWith("space:")) {
      const spaceId = sourceKey.slice("space:".length);
      groups = withoutSpaces(groups, new Set([spaceId]));
    }
    const aliveGroups = new Set(groups.map((g) => groupEntryKey(g.id)));
    const cleanedOrder = state.order.filter(
      (key) => !key.startsWith("group:") || aliveGroups.has(key),
    );
    const order = insertKey(cleanedOrder, sourceKey, targetKey, position, visibleKeys);
    return { groups, order };
  });
}

export function reorderSpaceInGroup(
  groupId: string,
  sourceSpaceId: string,
  targetSpaceId: string,
  position: "before" | "after",
): void {
  if (!groupId || !sourceSpaceId || !targetSpaceId || sourceSpaceId === targetSpaceId) return;
  updateState((state) => {
    const cleaned = withoutSpaces(state.groups, new Set([sourceSpaceId]));
    const groups = cleaned.map((group) => {
      if (group.id !== groupId) return group;
      const list = group.spaceIds.filter((id) => id !== sourceSpaceId);
      const idx = list.indexOf(targetSpaceId);
      if (idx < 0) return { ...group, spaceIds: [...list, sourceSpaceId] };
      const at = position === "before" ? idx : idx + 1;
      return { ...group, spaceIds: [...list.slice(0, at), sourceSpaceId, ...list.slice(at)] };
    });
    const order = state.order.filter((key) => key !== spaceEntryKey(sourceSpaceId));
    return { groups, order };
  });
}

export function renameSpaceGroup(groupId: string, name: string): void {
  const trimmed = name.trim();
  if (!groupId || !trimmed) return;
  updateState((state) => ({
    ...state,
    groups: state.groups.map((group) =>
      group.id === groupId ? { ...group, name: trimmed } : group,
    ),
  }));
}

export function toggleSpaceGroup(groupId: string): void {
  updateState((state) => ({
    ...state,
    groups: state.groups.map((group) =>
      group.id === groupId ? { ...group, expanded: !group.expanded } : group,
    ),
  }));
}

export function ungroupSpaces(groupId: string): void {
  updateState((state) => {
    const target = state.groups.find((g) => g.id === groupId);
    const groups = state.groups.filter((g) => g.id !== groupId);
    const gKey = groupEntryKey(groupId);
    const at = state.order.indexOf(gKey);
    const replacement = (target?.spaceIds ?? []).map(spaceEntryKey);
    const order =
      at >= 0
        ? [...state.order.slice(0, at), ...replacement, ...state.order.slice(at + 1)]
        : state.order.filter((k) => k !== gKey);
    return { groups, order };
  });
}
