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

export type LimitProviderId = "claude" | "codex";

export interface ProviderLimits {
  id: LimitProviderId;
  status: "ok" | "noData" | "notInstalled" | "signedOut" | "offline" | "error";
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

export const usageLimits = (options?: { providers?: LimitProviderId[]; refresh?: boolean }) =>
  invoke<LimitsResult>("engine_usage_limits", {
    providers: options?.providers ?? null,
    refresh: options?.refresh ?? false,
  });
