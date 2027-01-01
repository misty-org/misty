import type { ChatPullRequest, ChecksState, PullRequestState } from "@misty/agent-kit/build/fixes";
import type { ItemTone } from "@misty-ui/mobile";

const checks: Record<ChecksState, string> = {
  passing: "Checks passed",
  failing: "Checks failed",
  pending: "Checks running",
  unreadable: "Checks can’t be read",
  none: "No checks",
};
export const checksLabel = (state: ChecksState) => checks[state];

/** How a pull request stands, the thing that holds it up first. Checks that can't be read never look like passing. */
export function pullBadge(pull: PullRequestState): { label: string; tone: ItemTone } {
  if (pull.state === "merged") return { label: "Merged", tone: "violet" };
  if (pull.state === "closed") return { label: "Closed", tone: "red" };
  if (pull.conflicts) return { label: "Conflicts", tone: "red" };
  if (pull.checks === "failing") return { label: checks.failing, tone: "red" };
  if (pull.state === "draft") return { label: "Draft", tone: "sand" };
  if (pull.ready) return { label: "Can be merged", tone: "green" };
  if (pull.checks === "passing") return { label: checks.passing, tone: "green" };
  return { label: checks[pull.checks], tone: pull.checks === "none" ? "sand" : "amber" };
}

export const isOpenPull = ({ state }: PullRequestState) => state === "open" || state === "draft";

export function fixWords(pull: ChatPullRequest) {
  if (pull.stage === "working")
    return pull.auto_fix
      ? `The chat works on it, pass ${pull.passes} of ${pull.most_passes}`
      : "The chat works on the checks. Misty pushes the fix.";
  if (pull.fix_why) return pull.fix_why;
  if (pull.auto_fix) return "Watches its checks, reviews and conflicts";
  return `Lets Misty fix checks, comments and conflicts, and push to ${pull.head}`;
}

export function autoMergeWords(pull: ChatPullRequest) {
  if (pull.merge_why) return pull.merge_why;
  return pull.auto_merge
    ? "Waits until everything is ready"
    : `Merges into ${pull.base} when the checks pass and nothing is left to fix`;
}

/** Everything that keeps an open pull request from being merged as it is. */
export function heldUpBy(pull: ChatPullRequest): string[] {
  if (pull.ready || !isOpenPull(pull)) return [];
  const comments = pull.open_comments;
  const found = [
    pull.state === "draft" ? "It is still a draft." : undefined,
    pull.conflicts ? `It has conflicts with ${pull.base}.` : undefined,
    pull.checks === "failing"
      ? pull.failing.length
        ? `These checks failed: ${pull.failing.join(", ")}.`
        : "Its checks failed."
      : undefined,
    pull.checks === "pending" ? "Its checks are still running." : undefined,
    pull.checks === "unreadable"
      ? "Its checks can’t be read, so nobody knows whether they passed."
      : undefined,
    comments
      ? `${comments === 1 ? "1 comment is" : `${comments} comments are`} still open.`
      : undefined,
  ].filter((line): line is string => Boolean(line));
  return found.length
    ? found
    : [pull.why || "Something else holds up the merge. Its page says more."];
}
