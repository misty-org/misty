import type { WorkspaceDraft, WorkspaceEntry } from "@misty-ui/desktop";
import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";
import { useMemo } from "react";
import { createHooks } from "@/shared/lib/seams";

import {
  normalizeCatalog,
  putInSpace,
  validTrackerRef,
  type LocalWorkspaceEntry,
  type WorkspaceCatalog,
  workspaceIn,
  workspacesIn,
} from "@/features/work/catalog";
import { spaceWindow, useSpaceWindowStore } from "@/features/app-windows";
export { normalizeCatalog, type LocalWorkspaceEntry, type WorkspaceCatalog };
const empty: WorkspaceCatalog = { items: [], groupBy: "none" };
const storage = createDeviceSettingMap<WorkspaceCatalog>({
  scope: "shell.local-workspaces.v1",
  normalize: normalizeCatalog,
  keyOf: accountGlobalKey,
});

export function useWorkspaceCatalog(scope: string | undefined) {
  return storage.useEntry(scope) ?? empty;
}
/** The workspaces of the window's Space, with the ones kept from Spaces the person left. */
export function useSpaceWorkspaces(scope: string | undefined): WorkspaceCatalog {
  const catalog = useWorkspaceCatalog(scope);
  const spaceId = useSpaceWindowStore((state) => state.identity.spaceId);
  return useMemo(
    () => ({ ...catalog, items: workspacesIn(catalog.items, spaceId) }),
    [catalog, spaceId],
  );
}
export function getWorkspaceCatalog(scope: string): WorkspaceCatalog {
  return storage.get(scope) ?? empty;
}
export function replaceWorkspaceCatalog(scope: string, catalog: WorkspaceCatalog): void {
  storage.set(scope, catalog);
}
export function subscribeWorkspaceCatalog(listener: () => void): () => void {
  return storage.subscribe(listener);
}
export function removeLocalWorkspace(scope: string, id: string) {
  storage.set(scope, (prev = empty) => ({
    ...prev,
    items: prev.items
      .filter((item) => item.id !== id)
      .map((item) => (item.parentId === id ? { ...item, parentId: undefined } : item)),
  }));
}
/** Puts workspaces in a Space, out of the archive if they were in it. */
export function moveWorkspacesToSpace(
  scope: string,
  ids: readonly string[],
  spaceId: string | null,
) {
  const moved = new Set(ids);
  const change = putInSpace(spaceId);
  storage.set(scope, (prev = empty) => ({
    ...prev,
    // A team belongs to one Space, so a workspace that leaves it isn't that team's anymore.
    items: prev.items.map((item) =>
      moved.has(item.id)
        ? {
            ...item,
            ...change,
            ...(item.spaceId && item.spaceId !== spaceId
              ? { projectId: undefined, taskId: undefined }
              : {}),
          }
        : item,
    ),
  }));
}
// Re-read current links at click time. Never restore an archived workspace implicitly or treat
// hashes as grants.
export function linkedTrackerWorkspace(scope: string, ref: string) {
  if (!validTrackerRef(ref)) return;
  return storage
    .get(scope)
    ?.items.filter(
      (item) =>
        !item.archived && item.trackerRef === ref && workspaceIn(item, spaceWindow().spaceId),
    )
    .sort((a, b) => (b.visitedAt ?? 0) - (a.visitedAt ?? 0))[0]?.id;
}
export function createLocalWorkspace(
  scope: string,
  draft: WorkspaceDraft,
  taskId?: string,
  trackerRef?: string,
  spaceId: string | null = spaceWindow().spaceId,
) {
  const id = "local-" + crypto.randomUUID();
  const now = Date.now();
  const entry: LocalWorkspaceEntry = {
    ...draft,
    id,
    taskId: draft.projectId ? taskId : undefined,
    trackerRef: validTrackerRef(trackerRef),
    spaceId: spaceId ?? undefined,
    lastActivityAt: now,
    visitedAt: now,
  };
  storage.set(scope, (prev = empty) => ({ ...prev, items: [entry, ...prev.items] }));
  return id;
}
export function updateLocalWorkspace(
  scope: string,
  id: string,
  changes: Partial<Omit<WorkspaceEntry, "id">> &
    Pick<LocalWorkspaceEntry, "sleeping" | "folded" | "parentId" | "trackerRef">,
) {
  storage.set(scope, (prev = empty) => ({
    ...prev,
    items: prev.items.map((item) =>
      item.id === id
        ? {
            ...item,
            ...changes,
            taskId:
              "projectId" in changes && item.projectId !== changes.projectId
                ? undefined
                : item.taskId,
          }
        : item,
    ),
  }));
}

export const worktreesChanged = createHooks<[scope: string]>();
