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

export interface ResetCredit {
  id: string;
  resetType?: string | null;
  status?: string | null;
  grantedAt?: number | null;
  expiresAt?: number | null;
  title?: string | null;
  description?: string | null;
}

export interface ResetCredits {
  availableCount: number;
  credits?: ResetCredit[] | null;
}

export type SessionProvider =
  "claude" | "codex" | "cursor" | "kimi" | "kilo" | "openrouter" | "opencode" | "huggingface";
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
  resetCredits?: ResetCredits | null;
  fetchedAt: number | null;
  error: string | null;
  source: string;
}

export const limitProviderNames: Record<LimitProviderId, string> = {
  claude: "Claude Code",
  codex: "Codex",
  agy: "Antigravity",
  grok: "Grok",
  cursor: "Cursor",
  kimi: "Kimi",
  kilo: "Kilo Code",
  openrouter: "OpenRouter",
  opencode: "OpenCode Go",
  huggingface: "Hugging Face",
};
export const limitProviderIds = Object.keys(limitProviderNames) as LimitProviderId[];

export const LOW_USAGE_THRESHOLD_PERCENT = 85;

const checks: Record<CheckableProvider, string> = {
  grok: "grok usage --json",
  agy: "agy usage --output-format json",
};
export const canCheck = (id: LimitProviderId): id is CheckableProvider => Object.hasOwn(checks, id);

/** What a check that starts the CLI does, to agree to first. */
export const checkExplanation = (id: CheckableProvider, computer = "this computer") =>
  `Run ${checks[id]} on ${computer}? The CLI may contact ${limitProviderNames[id]} using your current sign-in. No prompt will be sent.`;

export function windowLength(seconds: number): string {
  const hours = Math.max(1, Math.round(seconds / 3600));
  if (hours < 24) return `${hours}-hour`;
  const days = Math.round(hours / 24);
  if (days === 1) return "Daily";
  if (days === 7) return "Weekly";
  if (days >= 28 && days <= 31) return "Monthly";
  if (days % 7 === 0) return `${days / 7}-week`;
  return `${days}-day`;
}

export function windowLabel(window: LimitWindow): string {
  if (window.label) return window.label;
  if (window.windowSeconds) return windowLength(window.windowSeconds);
  if (window.kind === "weekly") return "Weekly";
  return window.kind === "session" ? "Session" : "Other";
}

export function formatSavedResets(count: number): string {
  return count === 1 ? "1 saved reset" : `${count} saved resets`;
}

export function earliestAvailableResetCredit(
  resetCredits: ResetCredits | null | undefined,
): ResetCredit | undefined {
  const list = resetCredits?.credits;
  if (!list?.length) return undefined;
  const available = list.filter(
    (credit) => !credit.status || credit.status.toLowerCase() === "available",
  );
  if (!available.length) return undefined;
  return [...available].sort((a, b) => {
    const aExp = a.expiresAt ?? Number.MAX_SAFE_INTEGER;
    const bExp = b.expiresAt ?? Number.MAX_SAFE_INTEGER;
    if (aExp !== bExp) return aExp - bExp;
    return (a.grantedAt ?? Number.MAX_SAFE_INTEGER) - (b.grantedAt ?? Number.MAX_SAFE_INTEGER);
  })[0];
}

const ENGINE_TO_LIMIT_PROVIDER: Readonly<Record<string, LimitProviderId>> = {
  claude: "claude",
  "claude-code": "claude",
  codex: "codex",
  agy: "agy",
  antigravity: "agy",
  grok: "grok",
  cursor: "cursor",
  kimi: "kimi",
  kilo: "kilo",
  kilocode: "kilo",
  openrouter: "openrouter",
  opencode: "opencode",
  opencode2: "opencode",
  "opencode-go": "opencode",
  huggingface: "huggingface",
  hf: "huggingface",
  "hugging-face": "huggingface",
};

export function limitProviderForEngine(engine: string | undefined): LimitProviderId | undefined {
  if (!engine) return undefined;
  return ENGINE_TO_LIMIT_PROVIDER[engine.trim().toLowerCase()];
}

export interface LowUsageAlert {
  providerId: LimitProviderId;
  providerName: string;
  severity: "low" | "limited";
  window: LimitWindow;
  usedPercent: number;
  remainingPercent: number;
  /** Stable per-window identity so dismissal resets automatically when a new period starts. */
  resetKey: string;
  savedResetsCount: number;
}

export function evaluateLowUsage(
  snapshot: ProviderLimits | undefined,
  now = Date.now(),
  thresholdPercent = LOW_USAGE_THRESHOLD_PERCENT,
): LowUsageAlert | null {
  if (!snapshot || snapshot.status !== "ok") return null;
  const live = snapshot.windows.filter(
    (window) =>
      Number.isFinite(window.usedPercent) && (window.resetsAt == null || window.resetsAt > now),
  );
  if (!live.length) return null;

  const ranked = [...live].sort((a, b) => {
    const aLimited = Number(a.status === "rejected" || a.usedPercent >= 100);
    const bLimited = Number(b.status === "rejected" || b.usedPercent >= 100);
    if (aLimited !== bLimited) return bLimited - aLimited;
    return b.usedPercent - a.usedPercent;
  });

  const worst = ranked[0]!;
  const isLimited = worst.status === "rejected" || worst.usedPercent >= 100;
  if (!isLimited && worst.usedPercent < thresholdPercent) return null;

  const usedPercent = Math.round(Math.min(100, Math.max(0, worst.usedPercent)));
  const remainingPercent = Math.max(0, 100 - usedPercent);
  const savedResetsCount =
    snapshot.id === "codex" ? Math.max(0, snapshot.resetCredits?.availableCount ?? 0) : 0;

  return {
    providerId: snapshot.id,
    providerName: limitProviderNames[snapshot.id],
    severity: isLimited ? "limited" : "low",
    window: worst,
    usedPercent,
    remainingPercent,
    resetKey: `${snapshot.id}:${worst.id}:${worst.resetsAt ?? "none"}`,
    savedResetsCount,
  };
}

const errors = {
  signedOut: "Sign in to the CLI to see usage.",
  notInstalled: "This CLI is not installed.",
  offline: "Could not reach the provider. Check your connection or proxy settings.",
  error: "The CLI could not report usage.",
  unsupported: "Update this CLI to a version with a usage command.",
  noQuota: "The CLI reported no active quota windows.",
};

const noDataNotes: Partial<Record<LimitProviderId, string>> = {
  cursor: "Sign in to Cursor or set CURSOR_API_KEY to see usage.",
  kimi: "Sign in with kimi login or set KIMI_API_KEY to see usage.",
  kilo: "Sign in with kilo auth login or set KILO_API_KEY to see credit balance.",
  openrouter: "Set OPENROUTER_API_KEY or configure an OpenRouter channel to see usage.",
  opencode: "Sign in to OpenCode Go or set OPENCODE_API_KEY to see usage.",
  huggingface: "Run hf auth login or set HF_TOKEN to see usage.",
};

function formatCreditsLabel(credits: LimitCredits | null | undefined): string | undefined {
  if (!credits) return undefined;
  if (credits.unlimited) return "Unlimited credits";
  if (!credits.balance) return undefined;
  const trimmed = credits.balance.trim();
  if (!trimmed) return undefined;
  if (trimmed.startsWith("$") || /[a-zA-Z/]/.test(trimmed)) return trimmed;
  return credits.hasCredits ? `${trimmed} credits` : undefined;
}

/** What a CLI last said about its limits, in words. */
export function providerUsage(id: LimitProviderId, snapshot: ProviderLimits | undefined) {
  const creditsLabel = formatCreditsLabel(snapshot?.credits);
  const savedResetsCount =
    id === "codex" ? Math.max(0, snapshot?.resetCredits?.availableCount ?? 0) : 0;
  const savedResetsLabel = savedResetsCount > 0 ? formatSavedResets(savedResetsCount) : undefined;
  const details = [
    snapshot?.usingOverage && "Extra usage is active.",
    creditsLabel,
    savedResetsLabel,
  ]
    .filter(Boolean)
    .join(" ");
  const status = snapshot?.status ?? "noData";
  return {
    id,
    label: limitProviderNames[id],
    plan: snapshot?.plan,
    creditsLabel: creditsLabel ?? savedResetsLabel,
    fetchedAt: snapshot?.fetchedAt,
    error:
      status === "ok" || status === "noData"
        ? undefined
        : snapshot?.error?.trim() || errors[status],
    note:
      status === "noData"
        ? snapshot && canCheck(id)
          ? "Select this provider to check usage with your local CLI."
          : snapshot?.error?.trim() ||
            noDataNotes[id] ||
            `Waiting for a local ${limitProviderNames[id]} usage report.`
        : details || undefined,
    windows: (snapshot?.windows ?? []).map((window) => ({
      id: window.id,
      label: windowLabel(window),
      usedPercent: window.usedPercent,
      resetsAt: window.resetsAt,
      blocked: window.status === "rejected",
    })),
  };
}
