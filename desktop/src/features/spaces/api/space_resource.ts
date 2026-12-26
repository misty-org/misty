import {
  peekCachedResource,
  refreshCachedResource,
  refreshWatchedCachedResources,
  setCachedResource,
  useCachedResource,
  useCachedResources,
  type CachedResource,
  type CachedResources,
} from "@/api/cache/cached_resource";
import { readAPIAccountId } from "@/api/client/session";

export function spaceResourceKey(path: string): string {
  return `space:${epoch}:${readAPIAccountId()}:${path}`;
}

let epoch = 0;

export function useSpaceResource<T>(
  path: string | null,
  loader: () => Promise<T>,
): CachedResource<T> {
  return useCachedResource(path ? spaceResourceKey(path) : null, loader, { persist: "account" });
}

/** The same thing of several Spaces, each kept apart. */
export function useSpaceResources<T>(
  paths: readonly string[],
  loaderAt: (index: number) => Promise<T>,
): CachedResources<T> {
  return useCachedResources(paths.map(spaceResourceKey), loaderAt, { persist: "account" });
}

export function refreshSpaceResource<T>(
  path: string,
  loader: () => Promise<T>,
  options: { join?: boolean } = {},
): Promise<T> {
  return refreshCachedResource(spaceResourceKey(path), loader, "account", options);
}

export function setSpaceResource<T>(path: string, next: T | ((previous: T | undefined) => T)) {
  setCachedResource(spaceResourceKey(path), next, "account");
}

export function peekSpaceResource<T>(path: string): T | undefined {
  return peekCachedResource<T>(spaceResourceKey(path));
}

export function refreshWatchedSpaceResources(): Promise<void> {
  return refreshWatchedCachedResources(spaceResourceKey(""));
}

export function forgetSpaceResources() {
  epoch += 1;
}
