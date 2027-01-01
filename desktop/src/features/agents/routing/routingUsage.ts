import { useEffect } from "react";
import { create } from "zustand";
import type { ProviderLimits } from "@misty/agent-kit/usage/providerUsage";
import { cachedUsageLimits } from "@features/agents/engine-config/usage";

const REFRESH_TTL_MS = 30_000;

interface RoutingUsageState {
  snapshots: ProviderLimits[];
  fetchedAt: number;
  loading: boolean;
  refresh: (force?: boolean) => Promise<ProviderLimits[]>;
}

let inFlight: Promise<ProviderLimits[]> | null = null;

export const useRoutingUsageStore = create<RoutingUsageState>((set, get) => ({
  snapshots: [],
  fetchedAt: 0,
  loading: false,
  async refresh(force = false) {
    const state = get();
    if (!force && state.fetchedAt > 0 && Date.now() - state.fetchedAt < REFRESH_TTL_MS) {
      return state.snapshots;
    }
    if (inFlight) return inFlight;
    if (state.snapshots.length === 0) set({ loading: true });
    inFlight = cachedUsageLimits()
      .then((result) => {
        const current = get();
        const same = JSON.stringify(current.snapshots) === JSON.stringify(result.providers);
        if (same && !current.loading) {
          set({ fetchedAt: Date.now() });
          return current.snapshots;
        }
        set({
          snapshots: same ? current.snapshots : result.providers,
          fetchedAt: Date.now(),
          loading: false,
        });
        return same ? current.snapshots : result.providers;
      })
      .catch(() => {
        set({ loading: false });
        return get().snapshots;
      })
      .finally(() => {
        inFlight = null;
      });
    return inFlight;
  },
}));

/**
 * Reads local cached provider usage snapshots from within `features/agents` without crossing into
 * `desktop/shell`. When a host caller passes live snapshots via `override`, those take precedence.
 */
export function useRoutingUsageSnapshots(
  enabled: boolean,
  override?: readonly ProviderLimits[],
): readonly ProviderLimits[] {
  const snapshots = useRoutingUsageStore((state) => state.snapshots);

  useEffect(() => {
    if (!enabled || (override && override.length > 0)) return;
    void useRoutingUsageStore.getState().refresh(false);
    const interval = window.setInterval(() => {
      void useRoutingUsageStore.getState().refresh(true);
    }, 60_000);
    return () => window.clearInterval(interval);
  }, [enabled, override]);

  return override && override.length > 0 ? override : snapshots;
}
