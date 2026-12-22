import { workspaceStatus, type WorkspaceEntry, type WorkspaceGrouping } from "@misty/ui";
import { apiRequest } from "@/api/client/request";

export const MAX_SYNCED_ITEMS = 250;
export function fetchWorkMetadata<
  T extends { workspaces: LocalWorkspaceEntry[] } = { workspaces: LocalWorkspaceEntry[] },
>() {
  return apiRequest<T>("/me/work-sync");
}

export type LocalWorkspaceEntry = WorkspaceEntry & {
  taskId?: string;
  trackerRef?: string;
  parentId?: string;
  sleeping?: boolean;
  folded?: boolean;
};
export type WorkspaceCatalog = {
  items: LocalWorkspaceEntry[];
  groupBy: WorkspaceGrouping;
  showSleeping?: boolean;
};

export const validTrackerRef = (ref: unknown) =>
  typeof ref === "string" && /^[a-f0-9]{64}$/.test(ref) ? ref : undefined;
export const validId = /^local-[a-f0-9-]{36}$/;
const timestamp = (raw: unknown) =>
  typeof raw === "number" && Number.isFinite(raw) && raw > 0 ? raw : 0;

// Strictly local. Never store prompts, paths, credentials or terminal output in
// the catalog. Project membership is rechecked against the current Space.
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
      name: item.name.trim().slice(0, 80),
      trackerRef: validTrackerRef(item.trackerRef),
      status: workspaceStatus(item.status).id,
      projectId:
        typeof item.projectId === "string" && item.projectId.trim() ? item.projectId : undefined,
      taskId:
        typeof item.projectId === "string" &&
        item.projectId.trim() &&
        typeof item.taskId === "string" &&
        /^[a-zA-Z0-9_-]{1,128}$/.test(item.taskId)
          ? item.taskId
          : undefined,
      lastActivityAt: timestamp(item.lastActivityAt),
      visitedAt: timestamp(item.visitedAt) || undefined,
      archived: item.archived === true,
      ...(item.sleeping === true && !item.archived ? { sleeping: true } : {}),
      ...(item.folded === true ? { folded: true } : {}),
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

function workspaceFreshness(entry: LocalWorkspaceEntry): number {
  return Math.max(entry.lastActivityAt || 0, entry.visitedAt || 0);
}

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
