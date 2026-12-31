import { createPort } from "@/shared/lib/seams";
import type { Space } from "@/features/spaces";

export interface SpaceAttentionMark {
  count: number;
  state?: "waiting" | "working" | "results";
}

export interface ShellNavigationHost {
  switchSpace(spaceId: string): void;
  useFocusedRoute(): string;
  useActiveSpace(): Space | undefined;
}

export const shellNavigationPort = createPort<ShellNavigationHost>("shellNavigation");

export function shellSwitchSpace(spaceId: string): void {
  shellNavigationPort.maybe()?.switchSpace(spaceId);
}
