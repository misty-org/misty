import type {
  CheckableProvider,
  LimitProviderId,
  LimitWindow,
  ProviderLimits,
  SessionProvider,
} from "@misty/agent-kit/usage/providerUsage";
import { invoke } from "@api/native/invoke";

export type { CheckableProvider, LimitProviderId, LimitWindow, ProviderLimits };

interface LimitsResult {
  providers: ProviderLimits[];
}

/** Read recorded reports without launching any CLI. */
export const cachedUsageLimits = () => invoke<LimitsResult>("engine_cached_usage_limits");

export const usageLimits = (options?: { providers?: SessionProvider[]; refresh?: boolean }) =>
  invoke<LimitsResult>("engine_usage_limits", {
    providers: options?.providers ?? null,
    refresh: options?.refresh ?? false,
  });

/** Only the explicit per-provider confirmation may request the local CLI check. */
export const checkCliUsage = (provider: CheckableProvider, confirmed: true) =>
  invoke<ProviderLimits>("engine_check_cli_usage", { provider, confirmed });
