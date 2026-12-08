// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

import { useCallback } from "react";
import {
  refreshCachedResource,
  useCachedResource,
  useCachedResources,
} from "@/api/cache/cached_resource";
import { cliAPI, type CliSignInStatus, type CliVersionStatus } from "./api";

interface Probe {
  status: CliVersionStatus | null;
  signIn: CliSignInStatus | null;
}

let generation = 0;
const keyOf = (engine: string) =>
  generation ? `engine-cli/status:${engine}#${generation}` : `engine-cli/status:${engine}`;

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

async function probe(engine: string): Promise<Probe> {
  const [status, signIn] = await Promise.all([
    cliAPI.status(engine),
    cliAPI.signedIn(engine).catch(() => null),
  ]);
  return { status, signIn };
}

export function refreshCliStatus(engine: string): Promise<void> {
  return refreshCachedResource(keyOf(engine), () => probe(engine), "device").then(
    () => undefined,
    () => undefined,
  );
}

export interface CliVersionStatusView {
  status: CliVersionStatus | null;
  signIn: CliSignInStatus | null;
  loading: boolean;
  error: string | null;
  refresh: () => void;
}

export function useCliVersionStatus(engine: string): CliVersionStatusView {
  const resource = useCachedResource(engine ? keyOf(engine) : null, () => probe(engine), {
    persist: "device",
  });
  return {
    status: resource.data?.status ?? null,
    signIn: resource.data?.signIn ?? null,
    loading: resource.loading || resource.refreshing,
    error: resource.error ? errorText(resource.error) : null,
    refresh: useCallback(() => void refreshCliStatus(engine), [engine]),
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

export function resetCliStatusForTests() {
  generation += 1;
}
