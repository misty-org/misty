// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

import { useCallback, useSyncExternalStore } from "react";
import {
  refreshCachedResource,
  setCachedResource,
  useCachedResource,
  useCachedResources,
} from "@/api/cache/cached_resource";
import {
  cliAPI,
  type CliBackgroundUpdateState,
  type CliSignInStatus,
  type CliVersionStatus,
} from "./api";

interface Probe {
  status: CliVersionStatus | null;
  signIn: CliSignInStatus | null;
}

export interface CliUpdateState {
  updating: boolean;
  waiting: boolean;
  error: string | null;
}

type UpdateState = CliUpdateState;

const IDLE: UpdateState = { updating: false, waiting: false, error: null };
const updates = new Map<string, UpdateState>();
const listeners = new Set<() => void>();
let snapshot: Record<string, UpdateState> = {};

let generation = 0;
const keyOf = (engine: string) =>
  generation ? `engine-cli/status:${engine}#${generation}` : `engine-cli/status:${engine}`;

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

function patch(engine: string, partial: Partial<UpdateState>) {
  updates.set(engine, { ...(updates.get(engine) ?? IDLE), ...partial });
  snapshot = Object.fromEntries(updates);
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

async function probe(engine: string): Promise<Probe> {
  const [status, signIn] = await Promise.all([
    cliAPI.status(engine),
    cliAPI.signedIn(engine).catch(() => null),
  ]);
  if (updates.get(engine)?.error && !hasCliUpdate(status)) patch(engine, { error: null });
  return { status, signIn };
}

export function refreshCliStatus(engine: string): Promise<void> {
  return refreshCachedResource(keyOf(engine), () => probe(engine), "device").then(
    () => undefined,
    () => undefined,
  );
}

export function noteCliStatus(status: CliVersionStatus) {
  setCachedResource<Probe>(
    keyOf(status.engine),
    (previous) => ({ status, signIn: previous?.signIn ?? null }),
    "device",
  );
}

export function noteBackgroundUpdate(state: CliBackgroundUpdateState) {
  if (state.status) noteCliStatus(state.status);
  if (state.phase === "waiting")
    patch(state.engine, { waiting: true, updating: false, error: null });
  else if (state.phase === "updating")
    patch(state.engine, { waiting: false, updating: true, error: null });
  else if (state.phase === "failed")
    patch(state.engine, { waiting: false, updating: false, error: state.error });
  else patch(state.engine, { waiting: false, updating: false, error: null });
}

export function useCliUpdateStates(): Record<string, CliUpdateState> {
  return useSyncExternalStore(subscribe, () => snapshot);
}

export async function updateCli(engine: string, runId: string): Promise<void> {
  return update(engine, runId);
}

async function update(engine: string, runId: string): Promise<void> {
  patch(engine, { updating: true, waiting: false, error: null });
  try {
    await cliAPI.update(engine, runId);
  } catch (e) {
    patch(engine, { updating: false, error: errorText(e) });
    throw e;
  }
  patch(engine, { updating: false });
  await refreshCliStatus(engine);
}

export interface CliVersionStatusView {
  status: CliVersionStatus | null;
  signIn: CliSignInStatus | null;
  loading: boolean;
  error: string | null;
  updating: boolean;
  waiting: boolean;
  refresh: () => void;
  update: (runId: string) => Promise<void>;
}

export function useCliVersionStatus(engine: string): CliVersionStatusView {
  const resource = useCachedResource(engine ? keyOf(engine) : null, () => probe(engine), {
    persist: "device",
  });
  const local = useSyncExternalStore(subscribe, () => updates.get(engine) ?? IDLE);
  return {
    status: resource.data?.status ?? null,
    signIn: resource.data?.signIn ?? null,
    loading: resource.loading || resource.refreshing,
    error: local.error ?? (resource.error ? errorText(resource.error) : null),
    updating: local.updating,
    waiting: local.waiting,
    refresh: useCallback(() => void refreshCliStatus(engine), [engine]),
    update: useCallback((runId: string) => update(engine, runId), [engine]),
  };
}

export function useCliStatuses(
  engines: readonly string[],
  options: { probe?: boolean } = {},
): {
  statuses: Record<string, CliVersionStatus | null>;
  settled: boolean;
} {
  const keys = engines.map(keyOf);
  const read = useCachedResources<Probe>(keys, (key) => probe(engines[keys.indexOf(key)] ?? key), {
    persist: "device",
    load: options.probe ?? true,
  });
  const statuses: Record<string, CliVersionStatus | null> = {};
  let settled = true;
  engines.forEach((engine, index) => {
    const entry = read[keys[index]];
    statuses[engine] = entry?.data?.status ?? null;
    if (!entry?.data && !entry?.error) settled = false;
  });
  return { statuses, settled };
}

export const hasCliUpdate = (status: CliVersionStatus | null | undefined) =>
  Boolean(status?.installed && status.updateAvailable && status.updateKind);

export function resetCliStatusForTests() {
  generation += 1;
  updates.clear();
  snapshot = {};
}
