import {
  CheckCircle2,
  CircleDot,
  GitMerge,
  GitPullRequest,
  GitPullRequestDraft,
  XCircle,
} from "lucide-react";
import type { MouseEvent as ReactMouseEvent } from "react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Badge,
  type AvatarSize,
  type ForgeKind,
  type ItemTone,
} from "@misty/ui";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { personInitials } from "@/shared/lib/person_initials";
import { openExternalLink } from "@/shared/platform/open_external_link";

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
  return fallbackTones[hashString(handle.toLowerCase() || "u") % fallbackTones.length];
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

export function ForgeUserAvatar({
  login,
  forge = "github",
  size = "xs",
}: {
  login?: string | null;
  forge?: ForgeKind;
  size?: AvatarSize;
}) {
  const clean = (login ?? "").trim();
  const githubSrc =
    forge === "github" && /^[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,38})$/.test(clean)
      ? `https://github.com/${clean}.png?size=64`
      : undefined;
  return (
    <Avatar size={size} tone={toneForHandle(clean || "?")}>
      {githubSrc ? <AvatarImage src={githubSrc} alt={clean} /> : null}
      <AvatarFallback>{personInitials(clean || "?")}</AvatarFallback>
    </Avatar>
  );
}

function fallbackToneForLabel(name: string): ItemTone {
  const lower = name.trim().toLowerCase();
  if (/(bug|error|crash|fix|regression|security|critical|p0|urgent)/.test(lower)) return "red";
  if (/(enhancement|feature|feat|improvement|polish)/.test(lower)) return "teal";
  if (/(doc|documentation|guide|readme|spec)/.test(lower)) return "blue";
  if (/(question|help|discussion|rfc|research|idea)/.test(lower)) return "violet";
  if (/(good first|ready|approved|done|shipped|test|ci)/.test(lower)) return "green";
  if (/(design|ui|ux|theme|visual|style)/.test(lower)) return "pink";
  if (/(perf|performance|refactor|chore|debt|wip|blocked|warning)/.test(lower)) return "amber";
  if (/(mobile|ios|android|desktop|infra|ops)/.test(lower)) return "orange";
  return fallbackTones[hashString(lower) % fallbackTones.length];
}

export function ForgeLabelBadge({
  name,
  color,
  className,
}: {
  name: string;
  color?: string | null;
  className?: string;
}) {
  if (color && color.trim()) {
    return (
      <Badge color={color} className={className}>
        {name}
      </Badge>
    );
  }
  return (
    <Badge tone={fallbackToneForLabel(name)} className={className}>
      {name}
    </Badge>
  );
}

export function IssueStateIcon({ state }: { state: string }) {
  return state.toLowerCase() === "closed" ? (
    <CheckCircle2 className="size-4 shrink-0 text-tone-violet" aria-hidden="true" />
  ) : (
    <CircleDot className="size-4 shrink-0 text-tone-green" aria-hidden="true" />
  );
}

export function PrStateIcon({
  state,
  isDraft,
}: {
  state: string;
  isDraft?: boolean;
}) {
  const normalized = state.toLowerCase();
  if (normalized === "merged") {
    return <GitMerge className="size-4 shrink-0 text-tone-violet" aria-hidden="true" />;
  }
  if (normalized === "closed") {
    return <XCircle className="size-4 shrink-0 text-tone-red" aria-hidden="true" />;
  }
  if (isDraft) {
    return <GitPullRequestDraft className="size-4 shrink-0 text-cream-muted" aria-hidden="true" />;
  }
  return <GitPullRequest className="size-4 shrink-0 text-tone-green" aria-hidden="true" />;
}

export function GitFileStatusBadge({ status }: { status: string }) {
  const code = status.trim().toUpperCase().slice(0, 1) || "M";
  const tone: ItemTone =
    code === "A" || code === "U" || code === "?"
      ? "green"
      : code === "D"
        ? "red"
        : code === "R" || code === "C"
          ? "blue"
          : "amber";
  return (
    <Badge tone={tone} className="w-5 justify-center px-0 font-mono text-micro">
      {code === "?" ? "U" : code}
    </Badge>
  );
}

export function ForgeMarkdown({ text }: { text: string }) {
  const handleClick = (event: ReactMouseEvent<HTMLDivElement>) => {
    const anchor = (event.target as HTMLElement).closest("a");
    if (!anchor) return;
    const href = anchor.getAttribute("href") ?? "";
    if (/^https?:/i.test(href) || /^mailto:/i.test(href)) {
      event.preventDefault();
      void openExternalLink(href);
    }
  };
  return (
    <div onClick={handleClick} className="min-w-0">
      <MistyMarkdown size="control">{text}</MistyMarkdown>
    </div>
  );
}
