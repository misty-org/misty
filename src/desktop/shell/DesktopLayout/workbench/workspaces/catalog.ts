import type { CardActionRequest } from "./workspace_card_actions";
import {
  workspaceStatus,
  clampWorkspaceBoardColumnWidth,
  moveWorkspaceCards,
  type WorkspaceStatus,
  type WorkspaceDraft,
  type WorkspaceEntry,
  type WorkspaceGrouping,
} from "@misty/ui";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { create } from "zustand";
import { createHooks } from "@/shared/lib/seams";
import { localPagePath } from "@/desktop/shell/DesktopLayout/shell_modes";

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
const empty: WorkspaceCatalog = { items: [], groupBy: "none" };
const validTrackerRef = (ref: unknown) =>
  typeof ref === "string" && /^[a-f0-9]{64}$/.test(ref) ? ref : undefined;
const validId = /^local-[a-f0-9-]{36}$/;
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

const storage = createDeviceSettingMap<WorkspaceCatalog>({
  scope: "shell.local-workspaces.v1",
  normalize: normalizeCatalog,
});

export function useWorkspaceCatalog(scope: string | undefined) {
  return storage.useEntry(scope) ?? empty;
}
export function getWorkspaceCatalog(scope: string): WorkspaceCatalog {
  return storage.get(scope) ?? empty;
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
export function toggleSleepingWorkspaces(scope: string) {
  storage.set(scope, (prev = empty) => ({ ...prev, showSleeping: !prev.showSleeping }));
}
export function setWorkspaceGrouping(scope: string, groupBy: WorkspaceGrouping) {
  storage.set(scope, (previous) => ({ ...(previous ?? empty), groupBy }));
}
// As in Orca's openLinearIssueWorkspaceOrStart, re-read current links at click
// time. Never restore an archived workspace implicitly or treat hashes as grants.
export function linkedTrackerWorkspace(scope: string, ref: string) {
  if (!validTrackerRef(ref)) return;
  return storage
    .get(scope)
    ?.items.filter((item) => !item.archived && item.trackerRef === ref)
    .sort((a, b) => (b.visitedAt ?? 0) - (a.visitedAt ?? 0))[0]?.id;
}
export function createLocalWorkspace(
  scope: string,
  draft: WorkspaceDraft,
  taskId?: string,
  trackerRef?: string,
) {
  const id = "local-" + crypto.randomUUID();
  const now = Date.now();
  const entry: LocalWorkspaceEntry = {
    ...draft,
    id,
    taskId: draft.projectId ? taskId : undefined,
    trackerRef: validTrackerRef(trackerRef),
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
    Pick<LocalWorkspaceEntry, "sleeping" | "folded" | "parentId">,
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

/** Keep filtered rows, other groups and archives in their original slots. If this
 * group changed during a drag, its latest order wins over the stale gesture. */
export function reorderWorkspaceRows(
  scope: string,
  snapshot: WorkspaceCatalog,
  before: readonly string[],
  after: readonly string[],
) {
  const keys = new Set(before);
  if (
    !scope ||
    before.length < 2 ||
    keys.size !== before.length ||
    before.length !== after.length ||
    new Set(after).size !== keys.size ||
    after.some((id) => !keys.has(id))
  )
    return;
  const expected = new Map(snapshot.items.map((item) => ["local:" + item.id, item]));
  storage.set(scope, (previous) => {
    if (!previous || previous.groupBy !== snapshot.groupBy) return previous;
    const selected = previous.items.filter((item) => keys.has("local:" + item.id));
    if (
      selected.length !== keys.size ||
      selected.some((item, index) => {
        const old = expected.get(before[index]!);
        return (
          !old ||
          item.archived ||
          old.archived ||
          item.id !== old.id ||
          item.projectId !== old.projectId ||
          item.status !== old.status
        );
      })
    )
      return previous;
    const byId = new Map(selected.map((item) => ["local:" + item.id, item]));
    let index = 0;
    return {
      ...previous,
      items: previous.items.map((item) =>
        keys.has("local:" + item.id) ? byId.get(after[index++]!)! : item,
      ),
    };
  });
}

export function workspacePath(spaceId: string | null, id: string) {
  return localPagePath(spaceId, "workbench") + "?" + new URLSearchParams({ workspace: id });
}
export function workspaceRouteId(route?: string) {
  const [path, query] = route?.split("?") ?? [];
  if (!path?.endsWith("/workbench") || !query) return;
  const id = new URLSearchParams(query).get("workspace");
  return id && validId.test(id) ? id : undefined;
}

export type WorkspaceIntent =
  | { kind: "board" }
  | { kind: "maintenance" }
  | { kind: "trackers" }
  | { kind: "inspector"; initialTab?: "terminals" }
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
