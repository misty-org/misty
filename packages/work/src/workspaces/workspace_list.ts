import { workspaceStatusId, type WorkspaceEntry, type WorkspaceGrouping } from "@misty/ui/review";

export type LocalWorkspaceEntry = WorkspaceEntry & {
  taskId?: string;
  trackerRef?: string;
  parentId?: string;
  sleeping?: boolean;
  folded?: boolean;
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
  return [...byId.values()]
    .sort((a, b) => workspaceFreshness(b) - workspaceFreshness(a))
    .slice(0, MAX_SYNCED_ITEMS);
}
