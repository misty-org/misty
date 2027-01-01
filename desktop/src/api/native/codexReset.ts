import type { ProviderLimits } from "@misty/agent-kit/usage/providerUsage";
import { hasTauriInternals } from "@shared/platform/tauri";
import { invoke } from "./invoke";

export interface CodexUseResetResult {
  outcome: "reset" | "nothingToReset" | "noCredit" | "alreadyRedeemed" | string;
  limits: ProviderLimits;
}

export interface CodexUseResetOptions {
  /** Earliest-expiring banked credit ID when known; null lets Codex choose. */
  creditId?: string | null;
  /** Optional caller-supplied idempotency key for safe retries. */
  idempotencyKey?: string;
}

function createIdempotencyKey(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `${Date.now()}-${Math.random().toString(36).slice(2)}`;
}

/** Redeems one saved Codex manual rate-limit reset credit on this computer and refreshes Codex limits. */
export async function codexUseReset(options?: CodexUseResetOptions): Promise<CodexUseResetResult> {
  if (!hasTauriInternals()) {
    throw new Error("Codex saved resets are only available on the desktop app.");
  }
  return invoke<CodexUseResetResult>("engine_codex_use_reset", {
    creditId: options?.creditId ?? null,
    idempotencyKey: options?.idempotencyKey ?? createIdempotencyKey(),
  });
}
