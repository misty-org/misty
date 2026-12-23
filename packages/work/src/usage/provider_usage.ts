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

export type SessionProvider = "claude" | "codex";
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

export const limitProviderNames: Record<LimitProviderId, string> = {
  claude: "Claude Code",
  codex: "Codex",
  agy: "Antigravity",
  grok: "Grok",
};
export const limitProviderIds = Object.keys(limitProviderNames) as LimitProviderId[];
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

function windowLabel(window: LimitWindow) {
  if (window.label) return window.label;
  if (window.windowSeconds) return windowLength(window.windowSeconds);
  if (window.kind === "weekly") return "Weekly";
  return window.kind === "session" ? "Session" : "Other";
}

const errors = {
  signedOut: "Sign in to the CLI to see usage.",
  notInstalled: "This CLI is not installed.",
  offline: "Could not reach the provider. Check your connection or proxy settings.",
  error: "The CLI could not report usage.",
  unsupported: "Update this CLI to a version with a usage command.",
  noQuota: "The CLI reported no active quota windows.",
};

/** What a CLI last said about its limits, in words. */
export function providerUsage(id: LimitProviderId, snapshot: ProviderLimits | undefined) {
  const credits = snapshot?.credits;
  const creditsLabel = credits?.unlimited
    ? "Unlimited credits"
    : credits?.hasCredits && credits.balance
      ? `${credits.balance} credits`
      : undefined;
  const details = [snapshot?.usingOverage && "Extra usage is active.", creditsLabel]
    .filter(Boolean)
    .join(" ");
  const status = snapshot?.status ?? "noData";
  return {
    id,
    label: limitProviderNames[id],
    plan: snapshot?.plan,
    creditsLabel,
    fetchedAt: snapshot?.fetchedAt,
    error:
      status === "ok" || status === "noData"
        ? undefined
        : snapshot?.error?.trim() || errors[status],
    note:
      status === "noData"
        ? snapshot && canCheck(id)
          ? "Select this provider to check usage with your local CLI."
          : `Waiting for a local ${limitProviderNames[id]} usage report.`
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
