import { askBuild } from "./build_requests";

export type PullState = "open" | "draft" | "merged" | "closed";
/** Checks that couldn't be read are `unreadable`. They never count as passing. */
export type ChecksState = "passing" | "failing" | "pending" | "unreadable" | "none";
export type MergeMethod = "merge" | "squash" | "rebase";

/** A chat's pull request in short, for a list of chats. */
export type PullRequestState = {
  number: number;
  url: string;
  state: PullState;
  checks: ChecksState;
  conflicts: boolean;
  open_comments: number;
  /** Open, green, without conflicts or open comments, and nothing else holds up the merge. */
  ready: boolean;
  auto_fix: boolean;
  auto_merge: boolean;
  /** Why auto-fix or auto-merge stopped, or what the pull request waits for. Empty when there is nothing to say. */
  why: string;
};

export type FixStage = "off" | "watching" | "working" | "stopped" | "finished";
export type MergeStage = "off" | "waiting" | "queued" | "stopped" | "merged";

/** All of a chat's linked pull request, for its own controls. */
export type ChatPullRequest = PullRequestState & {
  title: string;
  /** The branch it comes from, and the one it goes into. */
  head: string;
  base: string;
  stage: FixStage;
  fix_why: string;
  merge_stage: MergeStage;
  merge_why: string;
  /** Passes since a person last wrote in the chat or changed the switch, and how many are allowed. */
  passes: number;
  most_passes: number;
  failing: string[];
  /** What the repository allows, and the one that will be used. */
  methods: MergeMethod[];
  method: MergeMethod;
  /** A one-time fix has something to work on. */
  can_fix_checks: boolean;
  /** When it was last read from the provider, and why that failed the last time. */
  seen_at: number;
  problem: string;
};

export type ChatPull = {
  pull: ChatPullRequest | null;
  /** The branch the chat works on. */
  branch: string | null;
  /** Why this chat can't have a pull request looked after, in words for its owner. */
  problem: string;
};

export type CommitAuthor = { name: string; email: string };

/** What applies to every chat in one repository on one computer. */
export type RepositoryFixes = {
  /** New pull requests from this repository's chats start with these. */
  auto_fix: boolean;
  auto_merge: boolean;
  /** Null uses the repository's own default. */
  method: MergeMethod | null;
  /** Review bots whose comments auto-fix may work on, by their GitHub names without `[bot]`. */
  bots: string[];
  /** Who Misty's commits are by. Null is the name Git has on this computer, which is `own`. */
  author: CommitAuthor | null;
  own: CommitAuthor | null;
};

/** Review bots people often use. None is on until the owner chooses it. */
export const KNOWN_REVIEW_BOTS = [
  { login: "coderabbitai", name: "CodeRabbit" },
  { login: "copilot-pull-request-reviewer", name: "Copilot code review" },
  { login: "cubic-dev-ai", name: "cubic" },
  { login: "greptile-apps", name: "Greptile" },
  { login: "sentry", name: "Sentry" },
] as const;

/** `checkout` is needed only on the computer itself, for a chat that hasn't had its first message yet. */
export type FixTarget = { conversation: string; checkout?: string };
/** A repository, by one of its chats or, on the computer itself, by a folder in it. */
export type RepositoryTarget = { conversation: string } | { checkout: string };

const ask = <T>(name: string, fields: Record<string, unknown>, host?: string | null) =>
  askBuild<T>("fixes", { ask: name, ...fields }, host);

/** Requests from another device are kept small. */
const CHATS_AT_ONCE = 100;

/** Each chat's pull request as this computer last saw it. A chat without one is left out. It asks no provider. */
export async function pullRequestStates(
  conversations: readonly string[],
  hostId?: string | null,
): Promise<Record<string, PullRequestState>> {
  const found: Record<string, PullRequestState> = {};
  for (let at = 0; at < conversations.length; at += CHATS_AT_ONCE) {
    const { states } = await ask<{ states: Record<string, PullRequestState> }>(
      "states",
      { conversations: conversations.slice(at, at + CHATS_AT_ONCE) },
      hostId,
    );
    Object.assign(found, states);
  }
  return found;
}

/** The chat's pull request. With `look` it is read from the provider now, and one for the chat's branch is linked. */
export const chatPull = (chat: FixTarget & { look?: boolean }, host?: string | null) =>
  ask<ChatPull>("chat", chat, host);
export const linkPull = (chat: FixTarget & { number: number }, host?: string | null) =>
  ask<ChatPull>("link", chat, host);
/** The chat, its branch and the pull request stay. Misty only stops looking after it. */
export const unlinkPull = (chat: FixTarget, host?: string | null) =>
  ask<ChatPull>("unlink", chat, host);
/** Turning it on lets Misty push this chat's fixes to the pull request's own branch. */
export const setAutoFix = (chat: FixTarget & { on: boolean }, host?: string | null) =>
  ask<ChatPull>("set_auto_fix", chat, host);
export const setAutoMerge = (
  chat: FixTarget & { on: boolean; method?: MergeMethod },
  host?: string | null,
) => ask<ChatPull>("set_auto_merge", chat, host);
/** One pass for the failing checks, apart from auto-fix. Asking for it lets Misty push this one fix. */
export const fixChecks = (chat: FixTarget, host?: string | null) =>
  ask<{ started: boolean }>("fix_checks", chat, host);
/** Puts the chat's commits on top of the newest base branch. Refused when someone else pushed in between. */
export const rebasePull = (chat: FixTarget, host?: string | null) =>
  ask<{ moved: boolean; said: string }>("rebase", chat, host);

export type ManySwitches = { auto_fix?: boolean; auto_merge?: boolean };
/** Several chats at once. A chat that can't is in `refused`, and the others still change. */
export const setManyPulls = (
  conversations: readonly string[],
  switches: ManySwitches,
  host?: string | null,
) =>
  ask<{ changed: string[]; refused: Record<string, string> }>(
    "set_many",
    { conversations, ...switches },
    host,
  );

export const repositoryFixes = (where: RepositoryTarget, host?: string | null) =>
  ask<RepositoryFixes>("repository", where, host);
export const setRepositoryFixes = (
  where: RepositoryTarget,
  change: Partial<Omit<RepositoryFixes, "own">>,
  host?: string | null,
) => ask<RepositoryFixes>("set_repository", { ...where, change }, host);

export type PullChoice = { number: number; title: string; head: string; author: string };
/** Open pull requests a chat can start from: their branch is in this repository, not in someone's fork. */
export const pullChoices = (where: RepositoryTarget, host?: string | null) =>
  ask<{ pulls: PullChoice[] }>("pulls", where, host);
/** Gets a branch from the remote, so that a worktree can be made on it. */
export const fetchBranch = (where: RepositoryTarget & { branch: string }, host?: string | null) =>
  ask<{ branch: string; local: boolean }>("fetch_branch", where, host);
