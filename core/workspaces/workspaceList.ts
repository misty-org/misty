import {
  workspaceStatusId,
  type WorkspaceEntry,
  type WorkspaceGrouping,
} from "@misty-ui/shared/review";

export type LocalWorkspaceEntry = WorkspaceEntry & {
  taskId?: string;
  trackerRef?: string;
  parentId?: string;
  sleeping?: boolean;
  folded?: boolean;
  /** The Space it is in. One from before workspaces had a Space has none until its owner picks one. */
  spaceId?: string;
  /** What that Space was called, once the person is no longer in it. Its workspaces are put away. */
  leftSpace?: string;
  /** The computer whose folder it opens. It is the only one that can run anything there. */
  deviceId?: string;
};
export type WorkspaceCatalog = {
  items: LocalWorkspaceEntry[];
  groupBy: WorkspaceGrouping;
  showSleeping?: boolean;
};

export const MAX_SYNCED_ITEMS = 250;
export const MAX_WORKSPACE_NAME = 80;

export const validTrackerRef = (ref: unknown) =>
  typeof ref === "string" && /^[a-f0-9]{64}$/.test(ref) ? ref : undefined;
export const validId = /^local-[a-f0-9-]{36}$/;
const shortId = /^[a-zA-Z0-9_-]{1,128}$/;
const timestamp = (raw: unknown) =>
  typeof raw === "number" && Number.isFinite(raw) && raw > 0 ? raw : 0;

// Never put prompts, paths, credentials or terminal output in the list: the server keeps it for
// every device. Project membership is rechecked against the current Space.
export function normalizeCatalog(raw: unknown): WorkspaceCatalog | undefined {
  if (!raw || typeof raw !== "object") return;
  const { items, groupBy, showSleeping } = raw as Partial<WorkspaceCatalog>;
  if (!Array.isArray(items)) return;
  const ids = new Set<string>();
  const saved: LocalWorkspaceEntry[] = [];
  for (const item of items) {
    if (
      !item ||
      typeof item.id !== "string" ||
      !validId.test(item.id) ||
      ids.has(item.id) ||
      typeof item.name !== "string" ||
      !item.name.trim()
    )
      continue;
    ids.add(item.id);
    saved.push({
      id: item.id,
      name: item.name.trim().slice(0, MAX_WORKSPACE_NAME),
      trackerRef: validTrackerRef(item.trackerRef),
      status: workspaceStatusId(item.status),
      projectId:
        typeof item.projectId === "string" && item.projectId.trim() ? item.projectId : undefined,
      taskId:
        typeof item.projectId === "string" &&
        item.projectId.trim() &&
        typeof item.taskId === "string" &&
        shortId.test(item.taskId)
          ? item.taskId
          : undefined,
      lastActivityAt: timestamp(item.lastActivityAt),
      visitedAt: timestamp(item.visitedAt) || undefined,
      archived: item.archived === true,
      ...(item.sleeping === true && !item.archived ? { sleeping: true } : {}),
      ...(item.folded === true ? { folded: true } : {}),
      ...(typeof item.spaceId === "string" && shortId.test(item.spaceId)
        ? { spaceId: item.spaceId }
        : {}),
      ...(item.archived === true && typeof item.leftSpace === "string" && item.leftSpace.trim()
        ? { leftSpace: item.leftSpace.trim().slice(0, MAX_WORKSPACE_NAME) }
        : {}),
      ...(typeof item.deviceId === "string" && shortId.test(item.deviceId)
        ? { deviceId: item.deviceId }
        : {}),
      ...(typeof item.parentId === "string" &&
      validId.test(item.parentId) &&
      item.parentId !== item.id
        ? { parentId: item.parentId }
        : {}),
    });
  }
  return {
    items: saved,
    ...(showSleeping === true ? { showSleeping: true } : {}),
    groupBy: groupBy === "workspace-status" || groupBy === "project" ? groupBy : "none",
  };
}

/** Whether a Space shows a workspace. One without a Space shows in each, until it is put in one. */
export const workspaceIn = (entry: LocalWorkspaceEntry, spaceId: string | null) =>
  !entry.spaceId || entry.spaceId === spaceId;

/** The workspaces a Space shows, with the ones the person kept from Spaces they left. */
export const workspacesIn = (items: readonly LocalWorkspaceEntry[], spaceId: string | null) =>
  items.filter((item) => workspaceIn(item, spaceId) || Boolean(item.archived && item.leftSpace));

/** What changes when a workspace comes back into a Space, or moves to one. */
export const putInSpace = (spaceId: string | null, at = Date.now()) => ({
  archived: false,
  leftSpace: undefined,
  spaceId: spaceId ?? undefined,
  lastActivityAt: at,
});

/**
 * Puts away the workspaces of Spaces the person is no longer in. They can still be read, and put
 * in another Space. `nameOf` knows what a Space was called.
 */
export function leaveSpaces(
  items: readonly LocalWorkspaceEntry[],
  joined: ReadonlySet<string>,
  nameOf: (spaceId: string) => string | undefined,
  at = Date.now(),
): LocalWorkspaceEntry[] {
  return items.map((item) =>
    item.spaceId && !joined.has(item.spaceId) && !(item.archived && item.leftSpace)
      ? {
          ...item,
          archived: true,
          sleeping: undefined,
          leftSpace: nameOf(item.spaceId) ?? "A Space you left",
          lastActivityAt: at,
        }
      : item,
  );
}

export const workspaceFreshness = (entry: LocalWorkspaceEntry) =>
  Math.max(entry.lastActivityAt || 0, entry.visitedAt || 0);

export function mergeWorkspaces(
  local: readonly LocalWorkspaceEntry[],
  remote: readonly LocalWorkspaceEntry[],
): LocalWorkspaceEntry[] {
  const safeRemote = normalizeCatalog({ items: [...remote], groupBy: "none" })?.items ?? [];
  const byId = new Map<string, LocalWorkspaceEntry>();
  for (const item of local) byId.set(item.id, item);
  for (const item of safeRemote) {
    const existing = byId.get(item.id);
    if (!existing || workspaceFreshness(item) > workspaceFreshness(existing)) {
      byId.set(item.id, item);
    }
  }
  const newest = (a: LocalWorkspaceEntry, b: LocalWorkspaceEntry) =>
    workspaceFreshness(b) - workspaceFreshness(a);
  // Only so many fit. The ones that were put away make room first.
  return [...byId.values()]
    .sort((a, b) => Number(!!a.archived) - Number(!!b.archived) || newest(a, b))
    .slice(0, MAX_SYNCED_ITEMS)
    .sort(newest);
}
