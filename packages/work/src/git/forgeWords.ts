import type { ItemTone, PullRequestAction } from "@misty-ui/shared/review";
import type { ForgePullRequest } from "./repositoryTypes";

export type ForgeKind = "github" | "gitlab" | "git";

const fallbackTones: ReadonlyArray<ItemTone> = [
  "teal",
  "blue",
  "violet",
  "green",
  "orange",
  "pink",
  "amber",
  "sand",
];

function hashString(input: string): number {
  let hash = 0;
  for (let i = 0; i < input.length; i += 1) {
    hash = (hash * 31 + input.charCodeAt(i)) | 0;
  }
  return Math.abs(hash);
}

export function toneForHandle(handle: string): ItemTone {
  return fallbackTones[hashString(handle.toLowerCase() || "u") % fallbackTones.length]!;
}

export function forgeKindFromUrl(url?: string | null): ForgeKind {
  const lower = (url ?? "").toLowerCase();
  if (lower.includes("gitlab")) return "gitlab";
  if (lower.includes("github") || !lower) return "github";
  return "git";
}

export function forgeLabelName(kind: ForgeKind): string {
  if (kind === "gitlab") return "GitLab";
  if (kind === "git") return "Git";
  return "GitHub";
}

export function formatForgeError(cause: unknown, fallback: string): string {
  if (cause instanceof Error && cause.message.trim()) return cause.message.trim();
  if (typeof cause === "string" && cause.trim()) return cause.trim();
  if (cause && typeof cause === "object" && "message" in cause) {
    const msg = (cause as { message?: unknown }).message;
    if (typeof msg === "string" && msg.trim()) return msg.trim();
  }
  return fallback;
}

export function relativeTime(iso?: string | null): string {
  if (!iso) return "";
  const parsed = Date.parse(iso);
  if (Number.isNaN(parsed)) return "";
  const sec = Math.max(0, Math.round((Date.now() - parsed) / 1000));
  if (sec < 60) return "just now";
  const mins = Math.round(sec / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.round(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.round(hours / 24);
  if (days < 30) return `${days}d ago`;
  return new Date(parsed).toLocaleDateString();
}

/** The color of a label the forge gives none. */
export function forgeLabelTone(name: string): ItemTone {
  const lower = name.trim().toLowerCase();
  if (/(bug|error|crash|fix|regression|security|critical|p0|urgent)/.test(lower)) return "red";
  if (/(enhancement|feature|feat|improvement|polish)/.test(lower)) return "teal";
  if (/(doc|documentation|guide|readme|spec)/.test(lower)) return "blue";
  if (/(question|help|discussion|rfc|research|idea)/.test(lower)) return "violet";
  if (/(good first|ready|approved|done|shipped|test|ci)/.test(lower)) return "green";
  if (/(design|ui|ux|theme|visual|style)/.test(lower)) return "pink";
  if (/(perf|performance|refactor|chore|debt|wip|blocked|warning)/.test(lower)) return "amber";
  if (/(mobile|ios|android|desktop|infra|ops)/.test(lower)) return "orange";
  return fallbackTones[hashString(lower) % fallbackTones.length]!;
}

export function reviewBadge(decision?: string | null): { label: string; tone: ItemTone } | null {
  if (!decision) return null;
  if (decision === "APPROVED") return { label: "Approved", tone: "green" };
  if (decision === "CHANGES_REQUESTED") return { label: "Changes requested", tone: "red" };
  if (decision === "REVIEW_REQUIRED") return { label: "Review required", tone: "amber" };
  return { label: decision.replace(/_/g, " "), tone: "blue" };
}

export function prStateTone(pr: Pick<ForgePullRequest, "state" | "isDraft">): ItemTone | undefined {
  const state = pr.state.toLowerCase();
  if (state === "merged") return "violet";
  if (state === "closed") return "red";
  if (pr.isDraft) return undefined;
  return "green";
}

export function prStateLabel({ state, isDraft }: Pick<ForgePullRequest, "state" | "isDraft">) {
  return isDraft ? "Draft" : state.charAt(0).toUpperCase() + state.slice(1).toLowerCase();
}

/** What can be done with a pull request besides reviewing and merging it. One in a stack merges with the stack. */
export function pullRequestMoves(pr: ForgePullRequest, stacked = false): PullRequestAction[] {
  if (!pr.headSha) return [];
  const state = pr.state.toLowerCase();
  if (state === "closed") return ["reopen"];
  if (state !== "open") return [];
  return [
    pr.isDraft ? "ready" : "draft",
    ...(pr.autoMerge && !stacked ? (["disable-auto"] as const) : []),
    "close",
  ];
}
