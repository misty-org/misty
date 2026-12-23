import { invoke } from "@/native/invoke";

export interface LimitWindow {
  id: string;
  kind: "session" | "weekly" | "other";
  label: string | null;
  usedPercent: number;
  windowSeconds: number | null;
  resetsAt: number | null;
  status?: "allowed" | "allowed_warning" | "rejected";
}

export interface LimitCredits {
  hasCredits: boolean;
  unlimited: boolean;
  balance: string | null;
}

type SessionProvider = "claude" | "codex";
export type CheckableProvider = "grok" | "agy";
export type LimitProviderId = SessionProvider | CheckableProvider;

export interface ProviderLimits {
  id: LimitProviderId;
  status:
    | "ok"
    | "noData"
    | "notInstalled"
    | "signedOut"
    | "offline"
    | "error"
    | "unsupported"
    | "noQuota";
  plan: string | null;
  windows: LimitWindow[];
  credits: LimitCredits | null;
  usingOverage: boolean | null;
  fetchedAt: number | null;
  error: string | null;
  source: string;
}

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
