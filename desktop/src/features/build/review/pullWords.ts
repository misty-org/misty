import type { ItemTone } from "@misty-ui/desktop";
import type {
  ChatPullRequest,
  ChecksState,
  MergeMethod,
  PullRequestState,
} from "@misty/agent-kit/build/fixes";

export const methodName: Record<MergeMethod, string> = {
  merge: "Merge commit",
  squash: "Squash",
  rebase: "Rebase",
};

const checksName: Record<ChecksState, string> = {
  passing: "Checks passed",
  failing: "Checks failed",
  pending: "Checks running",
  unreadable: "Checks unreadable",
  none: "No checks",
};

export function pullBadge(pull: PullRequestState): { label: string; tone: ItemTone } {
  if (pull.state === "merged") return { label: "Merged", tone: "violet" };
  if (pull.state === "closed") return { label: "Closed", tone: "red" };
  if (pull.conflicts) return { label: "Conflicts", tone: "red" };
  if (pull.checks === "failing") return { label: checksName.failing, tone: "red" };
  if (pull.state === "draft") return { label: "Draft", tone: "sand" };
  if (pull.ready) return { label: "Can be merged", tone: "green" };
  if (pull.checks === "passing") return { label: checksName.passing, tone: "green" };
  return { label: checksName[pull.checks], tone: pull.checks === "none" ? "sand" : "amber" };
}

export const isOpenPull = (pull: PullRequestState) =>
  pull.state === "open" || pull.state === "draft";

export function fixWords(pull: ChatPullRequest): string {
  if (pull.stage === "working")
    return pull.auto_fix
      ? `The chat works on it, pass ${pull.passes} of ${pull.most_passes}`
      : "The chat works on the checks. Misty pushes the fix";
  if (pull.fix_why) return pull.fix_why;
  if (pull.auto_fix) return "Watches its checks, reviews and conflicts";
  return `Lets Misty fix checks, comments and conflicts, and push to ${pull.head}`;
}

export function mergeWords(pull: ChatPullRequest): string {
  if (pull.merge_why) return pull.merge_why;
  return pull.auto_merge
    ? "Waits until everything is ready"
    : `Merges into ${pull.base} when the checks pass and nothing is left to fix`;
}
