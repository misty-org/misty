import { createPort } from "@/shared/lib/seams";
import type { Space } from "@/features/spaces";

export interface SpaceAttentionMark {
  count: number;
  state?: "waiting" | "working" | "results";
}

export interface ShellNavigationHost {
  switchSpace(spaceId: string): void;
  openRoute(route: string): void;
  useFocusedRoute(): string;
  useAttentionCounts(): { bySpace: Map<string, SpaceAttentionMark> };
  useActiveSpace(): Space | undefined;
}

export const shellNavigationPort = createPort<ShellNavigationHost>("shellNavigation");

const EMPTY_COUNTS: { bySpace: Map<string, SpaceAttentionMark> } = { bySpace: new Map() };

export function useShellFocusedRoute(): string {
  const host = shellNavigationPort.maybe();
  return host ? host.useFocusedRoute() : "";
}

export function useShellAttentionCounts(): { bySpace: Map<string, SpaceAttentionMark> } {
  const host = shellNavigationPort.maybe();
  return host ? host.useAttentionCounts() : EMPTY_COUNTS;
}

export function useShellActiveSpace(): Space | undefined {
  const host = shellNavigationPort.maybe();
  return host ? host.useActiveSpace() : undefined;
}

export function shellSwitchSpace(spaceId: string): void {
  shellNavigationPort.maybe()?.switchSpace(spaceId);
}

export function shellOpenRoute(route: string): void {
  shellNavigationPort.maybe()?.openRoute(route);
}
