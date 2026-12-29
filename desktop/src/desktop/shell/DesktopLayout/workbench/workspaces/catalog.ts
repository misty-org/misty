import type { CardActionRequest } from "./workspace_card_actions";
import {
  clampWorkspaceBoardColumnWidth,
  moveWorkspaceCards,
  type WorkspaceStatus,
  type WorkspaceDraft,
  type WorkspaceEntry,
} from "@misty/ui";
import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useMemo } from "react";
import { create } from "zustand";
import { createHooks } from "@/shared/lib/seams";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/shell_modes";

import {
  normalizeCatalog,
  putInSpace,
  validId,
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
export function currentWorkspace(scope: string, id: string) {
  return storage.get(scope)?.items.find((item) => item.id === id && !item.archived);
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
export function toggleSleepingWorkspaces(scope: string) {
  storage.set(scope, (prev = empty) => ({ ...prev, showSleeping: !prev.showSleeping }));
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

export function workspacePath(_spaceId: string | null, id: string) {
  return globalPagePath("workbench") + "?" + new URLSearchParams({ workspace: id });
}
export function workspaceRouteId(route?: string) {
  const [path, query] = route?.split("?") ?? [];
  // A saved Editor tab opens its workspace in Work.
  if (
    (path !== "/build" &&
      path !== "/work" &&
      path !== "/editor" &&
      !path?.endsWith("/workbench") &&
      !path?.endsWith("/editor")) ||
    !query
  )
    return;
  const id = new URLSearchParams(query).get("workspace");
  return id && validId.test(id) ? id : undefined;
}

export type WorkspaceIntent =
  | { kind: "board" }
  | { kind: "maintenance" }
  | { kind: "trackers" }
  | { kind: "switch" }
  | {
      kind: "new";
      suggestedName?: string;
      trackerRef?: string;
      taskId?: string;
      projectId?: string;
      folder?: string;
      isolated?: boolean;
      repositorySource?: { base?: string; branch: string };
      initialStatus?: WorkspaceStatus;
    }
  | { kind: "edit"; id: string };
type WorkspaceRequest =
  | WorkspaceIntent
  | CardActionRequest
  | { kind: "resumeTask"; id: string; taskId: string; projectId: string };
export const requestWorkspace = createHooks<[scope: string, intent: WorkspaceRequest]>();

// The rail and keyboard command share the same live Workbench panel. Never
// persist an open modal or project its state into another account or Space.
export const useWorkspaceBoardButton = create<{ scope?: string; open: boolean }>(() => ({
  open: false,
}));

export const worktreesChanged = createHooks<[scope: string]>();

export const boardWidths = createDeviceSettingMap<number>({
  scope: "shell.workspace-board-column-width.v1",
  normalize: clampWorkspaceBoardColumnWidth,
});
export function moveWorkspaceSelection(
  scope: string,
  ids: readonly string[],
  to: WorkspaceStatus,
  before: string | null,
) {
  const at = Date.now();
  storage.set(scope, (previous = empty) => ({
    ...previous,
    items: moveWorkspaceCards(previous.items, ids, to, before, at),
  }));
}
