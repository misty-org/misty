import { useCallback, useSyncExternalStore } from "react";
import {
  defaultWorkspaceState,
  readWorkspaces,
  saveWorkspaces,
  workspaceStorageKey,
  type HubWorkspaceState,
} from "./hub_workspaces";

// A single owner for the existing Hub layout. A retained Hub and the Workbench
// sidebar must observe the same active workspace without remounting either pane.
const noSpace = defaultWorkspaceState();
const snapshots = new Map<string, HubWorkspaceState>();
const listeners = new Map<string, Set<() => void>>();
const snapshot = (spaceId: string) => {
  if (!spaceId) return noSpace;
  const current = snapshots.get(spaceId);
  if (current) return current;
  const loaded = readWorkspaces(spaceId);
  snapshots.set(spaceId, loaded);
  return loaded;
};

function publish(spaceId: string, next: HubWorkspaceState) {
  snapshots.set(spaceId, next);
  for (const notify of listeners.get(spaceId) ?? []) notify();
}

function subscribe(spaceId: string, notify: () => void) {
  if (!spaceId) return () => {};
  const group = listeners.get(spaceId) ?? new Set();
  listeners.set(spaceId, group);
  group.add(notify);
  const storage = (event: StorageEvent) => {
    if (event.key === workspaceStorageKey(spaceId)) publish(spaceId, readWorkspaces(spaceId));
  };
  window.addEventListener("storage", storage);
  return () => {
    window.removeEventListener("storage", storage);
    group.delete(notify);
    if (!group.size) {
      listeners.delete(spaceId);
      snapshots.delete(spaceId);
    }
  };
}

export function useHubWorkspaces(spaceId: string) {
  const listen = useCallback((notify: () => void) => subscribe(spaceId, notify), [spaceId]);
  return useSyncExternalStore(listen, () => snapshot(spaceId));
}

export function updateHubWorkspaces(
  spaceId: string,
  change: (previous: HubWorkspaceState) => HubWorkspaceState,
) {
  if (!spaceId) return;
  const previous = snapshot(spaceId);
  const next = change(previous);
  if (next === previous) return;
  saveWorkspaces(spaceId, next);
  publish(spaceId, next);
}

export function selectHubWorkspace(spaceId: string, workspaceId: string) {
  updateHubWorkspaces(spaceId, (prev) =>
    prev.workspaces.some((item) => item.id === workspaceId)
      ? { ...prev, activeId: workspaceId }
      : prev,
  );
}

export function createHubWorkspace(spaceId: string) {
  const id = `ws-${crypto.randomUUID().slice(0, 8)}`;
  updateHubWorkspaces(spaceId, (prev) => ({
    ...prev,
    activeId: id,
    workspaces: [
      ...prev.workspaces,
      {
        id,
        name: `Workspace ${prev.workspaces.length + 1}`,
        panes: [
          { key: `p-orchestrator-${id}`, kind: "orchestrator" },
          { key: `p-projects-${id}`, kind: "projects" },
        ],
      },
    ],
  }));
}
