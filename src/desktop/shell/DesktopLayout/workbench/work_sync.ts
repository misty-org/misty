import { useEffect, useRef } from "react";
import { apiResponse } from "@/api/client/request";
import { readAPIAuthToken } from "@/api/client/session";
import type {
  WorkspaceDockNode,
  WorkspacePane,
  WorkspaceTab,
  WorkspaceView,
} from "@/features/app-windows";
import { globalScopeKey, useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { isValidRemoteBotHostId, useCurrentDeviceId, type RemoteBotEntry } from "./bot_registry";
import {
  useEnvironmentStore,
  type EnvironmentPreset,
  type WorkspaceEnvironmentOverride,
} from "@/features/environment";
import {
  getWorkspaceCatalog,
  replaceWorkspaceCatalog,
  subscribeWorkspaceCatalog,
  type LocalWorkspaceEntry,
} from "./workspaces/catalog";

import { fetchWorkMetadata, MAX_SYNCED_ITEMS, mergeWorkspaces } from "@/features/work/catalog";
export { mergeWorkspaces };

export interface SyncedWorkTab {
  id: string;
  route: string;
  title?: string;
  pinned?: boolean;
  updatedAt: number;
}

export interface SyncedAutomationOwner {
  automationId: string;
  workspaceId: string;
  workspaceName: string;
  targetDeviceId?: string;
  updatedAt: number;
}

export interface WorkSyncPayload {
  workspaces: LocalWorkspaceEntry[];
  tabs: SyncedWorkTab[];
  bots: RemoteBotEntry[];
  presets?: EnvironmentPreset[];
  workspace_overrides?: WorkspaceEnvironmentOverride[];
  automation_owners?: SyncedAutomationOwner[];
}

export interface WorkSyncSnapshot extends WorkSyncPayload {
  revision: number;
  updated_at?: string;
}

export type PushWorkSyncResult =
  { ok: true; snapshot: WorkSyncSnapshot } | { ok: false; conflict: WorkSyncSnapshot };

const WORK_SYNC_ROUTE_PREFIXES = ["/work", "/tasks", "/hub", "/automations"] as const;

const MAX_SYNCED_TABS = 50;

const PUSH_DEBOUNCE_MS = 2_500;
const FOCUS_REFRESH_MIN_MS = 15_000;

export function isSyncableWorkRoute(route: string): boolean {
  const trimmed = route.trim();
  if (!trimmed || trimmed.startsWith("/spaces/")) return false;
  return WORK_SYNC_ROUTE_PREFIXES.some(
    (prefix) =>
      trimmed === prefix ||
      trimmed.startsWith(`${prefix}?`) ||
      trimmed.startsWith(`${prefix}#`) ||
      trimmed.startsWith(`${prefix}/`),
  );
}

function findLeafPane(node: WorkspaceDockNode, id: string): WorkspacePane | undefined {
  if (node.type === "leaf") return node.id === id ? node : undefined;
  return findLeafPane(node.first, id) ?? findLeafPane(node.second, id);
}

function firstLeafPane(node: WorkspaceDockNode): WorkspacePane {
  return node.type === "leaf" ? node : firstLeafPane(node.first);
}

function activeViewOfTab(tab: WorkspaceTab): WorkspaceView | undefined {
  const pane = findLeafPane(tab.root, tab.focusedPaneId) ?? firstLeafPane(tab.root);
  return pane.views.find((v) => v.id === pane.activeViewId) ?? pane.views[0];
}

export function extractWorkTabs(tabs: readonly WorkspaceTab[]): SyncedWorkTab[] {
  const seenRoutes = new Set<string>();
  const out: SyncedWorkTab[] = [];
  for (const tab of tabs) {
    const view = tab?.root ? activeViewOfTab(tab) : undefined;
    const route = view?.route;
    if (!route || !isSyncableWorkRoute(route) || seenRoutes.has(route)) continue;
    seenRoutes.add(route);
    const title = (tab.title || view.title || "").trim();
    out.push({
      id: tab.id,
      route,
      ...(title ? { title: title.slice(0, 120) } : {}),
      updatedAt:
        typeof view.lastFocusedAt === "number" && Number.isFinite(view.lastFocusedAt)
          ? view.lastFocusedAt
          : 0,
    });
    if (out.length >= MAX_SYNCED_TABS) break;
  }
  return out;
}

function botFreshness(entry: RemoteBotEntry): number {
  return Math.max(entry.lastOpenedAt || 0, entry.createdAt || 0);
}

export function mergeRemoteBots(
  local: readonly RemoteBotEntry[],
  remote: readonly RemoteBotEntry[],
  currentDeviceId?: string | null,
): RemoteBotEntry[] {
  const byId = new Map<string, RemoteBotEntry>();
  for (const item of local) {
    if (isValidRemoteBotHostId(item.hostId, currentDeviceId)) byId.set(item.id, item);
  }
  for (const item of remote) {
    if (!item || typeof item.id !== "string" || !item.id.trim()) continue;
    if (!isValidRemoteBotHostId(item.hostId, currentDeviceId)) continue;
    const existing = byId.get(item.id);
    if (!existing || botFreshness(item) > botFreshness(existing)) {
      byId.set(item.id, item);
    }
  }
  return [...byId.values()]
    .sort((a, b) => botFreshness(b) - botFreshness(a))
    .slice(0, MAX_SYNCED_ITEMS);
}

export function mergeWorkTabs(
  local: readonly SyncedWorkTab[],
  remote: readonly SyncedWorkTab[],
): SyncedWorkTab[] {
  const byRoute = new Map<string, SyncedWorkTab>();
  for (const tab of local) {
    if (isSyncableWorkRoute(tab.route)) byRoute.set(tab.route, tab);
  }
  for (const tab of remote) {
    if (!tab || typeof tab.route !== "string" || !isSyncableWorkRoute(tab.route)) continue;
    const existing = byRoute.get(tab.route);
    if (!existing || (tab.updatedAt || 0) > (existing.updatedAt || 0)) {
      byRoute.set(tab.route, tab);
    }
  }
  return [...byRoute.values()]
    .sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0))
    .slice(0, MAX_SYNCED_TABS);
}

export function mergeEnvironmentPresets(
  local: readonly EnvironmentPreset[],
  remote: readonly EnvironmentPreset[],
): EnvironmentPreset[] {
  const byId = new Map<string, EnvironmentPreset>();
  for (const item of local) {
    if (item && typeof item.presetId === "string" && item.presetId) byId.set(item.presetId, item);
  }
  for (const item of remote) {
    if (!item || typeof item.presetId !== "string" || !item.presetId) continue;
    const existing = byId.get(item.presetId);
    if (!existing || (item.updatedAt || 0) > (existing.updatedAt || 0)) {
      byId.set(item.presetId, item);
    }
  }
  return [...byId.values()]
    .sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0))
    .slice(0, MAX_SYNCED_ITEMS);
}

export function mergeWorkspaceOverrides(
  local: readonly WorkspaceEnvironmentOverride[],
  remote: readonly WorkspaceEnvironmentOverride[],
): WorkspaceEnvironmentOverride[] {
  const byId = new Map<string, WorkspaceEnvironmentOverride>();
  for (const item of local) {
    if (item && typeof item.workspaceId === "string" && item.workspaceId) {
      byId.set(item.workspaceId, item);
    }
  }
  for (const item of remote) {
    if (!item || typeof item.workspaceId !== "string" || !item.workspaceId) continue;
    const existing = byId.get(item.workspaceId);
    if (!existing || (item.updatedAt || 0) > (existing.updatedAt || 0)) {
      byId.set(item.workspaceId, item);
    }
  }
  return [...byId.values()]
    .sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0))
    .slice(0, MAX_SYNCED_ITEMS);
}

export function serializeWorkSyncPayload(payload: WorkSyncPayload): string {
  return JSON.stringify({
    workspaces: payload.workspaces,
    tabs: payload.tabs,
    bots: payload.bots,
    presets: payload.presets ?? [],
    workspace_overrides: payload.workspace_overrides ?? [],
    automation_owners: payload.automation_owners ?? [],
  });
}

function normalizeSnapshot(raw: Partial<WorkSyncSnapshot> | null | undefined): WorkSyncSnapshot {
  return {
    revision: typeof raw?.revision === "number" && raw.revision >= 0 ? raw.revision : 0,
    workspaces: Array.isArray(raw?.workspaces) ? raw.workspaces : [],
    tabs: Array.isArray(raw?.tabs) ? raw.tabs : [],
    bots: Array.isArray(raw?.bots) ? raw.bots : [],
    presets: Array.isArray(raw?.presets) ? raw.presets : [],
    workspace_overrides: Array.isArray(raw?.workspace_overrides) ? raw.workspace_overrides : [],
    automation_owners: Array.isArray(raw?.automation_owners) ? raw.automation_owners : [],
    updated_at: typeof raw?.updated_at === "string" ? raw.updated_at : undefined,
  };
}

export async function fetchWorkSync(): Promise<WorkSyncSnapshot> {
  const raw = await fetchWorkMetadata<WorkSyncSnapshot>();
  return normalizeSnapshot(raw);
}

export async function pushWorkSync(
  expectedRevision: number,
  payload: WorkSyncPayload,
): Promise<PushWorkSyncResult> {
  const res = await apiResponse("/me/work-sync", {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      expected_revision: expectedRevision,
      workspaces: payload.workspaces,
      tabs: payload.tabs,
      bots: payload.bots,
      presets: payload.presets ?? [],
      workspace_overrides: payload.workspace_overrides ?? [],
      automation_owners: payload.automation_owners ?? [],
    }),
  });
  if (res.status === 409) {
    const body = (await res.json().catch(() => ({}))) as { current?: WorkSyncSnapshot };
    return { ok: false, conflict: normalizeSnapshot(body.current) };
  }
  if (!res.ok) {
    throw new Error(`Work sync failed (${res.status})`);
  }
  const snapshot = (await res.json()) as WorkSyncSnapshot;
  return { ok: true, snapshot: normalizeSnapshot(snapshot) };
}

function readLocalPayload(scope: string): WorkSyncPayload {
  const catalog = getWorkspaceCatalog(scope);
  const envState = useEnvironmentStore.getState();
  if (envState.scope !== scope) {
    envState.loadScope(scope);
  }
  const nextEnv = useEnvironmentStore.getState();
  return {
    workspaces: catalog.items,
    tabs: [],
    bots: [],
    presets: nextEnv.presets,
    workspace_overrides: Object.values(nextEnv.workspaceOverrides),
    automation_owners: [],
  };
}

export function useWorkSync(enabled: boolean): void {
  const { account, profile, windowId } = useNavigationOwner();
  const currentDeviceId = useCurrentDeviceId();
  const revisionRef = useRef(0);
  const lastHashRef = useRef("");
  const applyingRef = useRef(false);
  const lastPullAtRef = useRef(0);

  useEffect(() => {
    if (!enabled || !account || account === "local" || !readAPIAuthToken()) return;
    const scope = globalScopeKey(account, profile, windowId);
    let disposed = false;
    let pushTimer: ReturnType<typeof setTimeout> | undefined;

    const applyRemote = (remote: WorkSyncSnapshot): WorkSyncPayload => {
      const local = readLocalPayload(scope);
      const workspaces = mergeWorkspaces(local.workspaces, remote.workspaces);
      const presets = mergeEnvironmentPresets(local.presets ?? [], remote.presets ?? []);
      const workspaceOverrides = mergeWorkspaceOverrides(
        local.workspace_overrides ?? [],
        remote.workspace_overrides ?? [],
      );
      const merged: WorkSyncPayload = {
        workspaces,
        tabs: [],
        bots: [],
        presets,
        workspace_overrides: workspaceOverrides,
        automation_owners: remote.automation_owners ?? [],
      };

      applyingRef.current = true;
      try {
        const currentCatalog = getWorkspaceCatalog(scope);
        if (JSON.stringify(currentCatalog.items) !== JSON.stringify(workspaces)) {
          replaceWorkspaceCatalog(scope, { ...currentCatalog, items: workspaces });
        }
        const envStore = useEnvironmentStore.getState();
        if (
          JSON.stringify(envStore.presets) !== JSON.stringify(presets) ||
          JSON.stringify(Object.values(envStore.workspaceOverrides)) !==
            JSON.stringify(workspaceOverrides)
        ) {
          envStore.replaceSyncedEnvironment(presets, workspaceOverrides);
        }
      } finally {
        applyingRef.current = false;
      }
      revisionRef.current = remote.revision;
      return merged;
    };

    const pushNow = async (payload: WorkSyncPayload, allowRetry = true): Promise<void> => {
      if (disposed || !readAPIAuthToken()) return;
      const hash = serializeWorkSyncPayload(payload);
      if (hash === lastHashRef.current) return;
      try {
        const result = await pushWorkSync(revisionRef.current, payload);
        if (disposed) return;
        if (result.ok) {
          revisionRef.current = result.snapshot.revision;
          lastHashRef.current = hash;
          return;
        }
        const merged = applyRemote(result.conflict);
        lastHashRef.current = serializeWorkSyncPayload(result.conflict);
        if (allowRetry) await pushNow(merged, false);
      } catch {
        // Offline or transient network error; local Work remains unaffected.
      }
    };

    const pull = async () => {
      if (disposed || !readAPIAuthToken()) return;
      lastPullAtRef.current = Date.now();
      try {
        const remote = await fetchWorkSync();
        if (disposed) return;
        const remoteHash = serializeWorkSyncPayload(remote);
        const merged = applyRemote(remote);
        const mergedHash = serializeWorkSyncPayload(merged);
        lastHashRef.current = remoteHash;
        if (mergedHash !== remoteHash) {
          await pushNow(merged, true);
        }
      } catch {
        // Offline or server doesn't support /me/work-sync yet; stay quiet.
      }
    };

    const schedulePush = () => {
      if (applyingRef.current || disposed) return;
      clearTimeout(pushTimer);
      pushTimer = setTimeout(() => {
        void pushNow(readLocalPayload(scope), true);
      }, PUSH_DEBOUNCE_MS);
    };

    const onWake = () => {
      if (document.visibilityState === "hidden") return;
      if (Date.now() - lastPullAtRef.current < FOCUS_REFRESH_MIN_MS) return;
      void pull();
    };

    void pull();
    const unsubCatalog = subscribeWorkspaceCatalog(schedulePush);
    const unsubEnv = useEnvironmentStore.subscribe(schedulePush);
    window.addEventListener("focus", onWake);
    document.addEventListener("visibilitychange", onWake);

    return () => {
      disposed = true;
      clearTimeout(pushTimer);
      unsubCatalog();
      unsubEnv();
      window.removeEventListener("focus", onWake);
      document.removeEventListener("visibilitychange", onWake);
    };
  }, [account, currentDeviceId, enabled, profile, windowId]);
}
