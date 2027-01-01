import type { PullRequestStack } from "@misty-ui/shared/review";
import type { ForgePullRequest } from "./repositoryTypes";

export const stackUnread = "Couldn’t verify GitHub stack membership. Refresh before merging.";

export const stackPending = "GitHub hasn’t confirmed the merge. Check GitHub before refreshing.";

// Show reviewed host messages only. Never render raw CLI or provider output.
export function stackFailure(cause: string, rebase: boolean) {
  if (cause === "This pull request or stack changed. Refresh the review.") return cause;
  if (rebase) {
    if (
      cause === "Check write access, active auto-merges and the repository for every open layer." ||
      cause === "Couldn’t prepare the rebase. Check the branch heads and GitHub access." ||
      /^Couldn’t rebase #[1-9][0-9]{0,15}\. No remote branches changed\.$/.test(cause)
    )
      return cause;
    return "Couldn’t confirm the stack rebase. Check GitHub and refresh before trying again.";
  }
  return cause === "GitHub refused this stack merge. Check branch rules and required reviews."
    ? cause
    : "Couldn’t confirm the stack merge. Check GitHub and refresh before trying again.";
}

/** Whether a stack that was read has this pull request in it as it is shown. */
export function stackMatches(stack: PullRequestStack, pr: ForgePullRequest) {
  const numbers = new Set<number>();
  if (
    !Number.isSafeInteger(stack.number) ||
    stack.number < 1 ||
    !stack.base.trim() ||
    !stack.viewer.trim() ||
    !Array.isArray(stack.layers)
  )
    return false;
  for (const layer of stack.layers) {
    if (
      !Number.isSafeInteger(layer.number) ||
      layer.number < 1 ||
      numbers.has(layer.number) ||
      !layer.headBranch.trim() ||
      typeof layer.title !== "string" ||
      typeof layer.isDraft !== "boolean" ||
      !["open", "closed", "merged"].includes(layer.state) ||
      typeof layer.headSha !== "string" ||
      (layer.headSha && !/^[0-9a-f]{40}$/i.test(layer.headSha))
    )
      return false;
    numbers.add(layer.number);
  }
  const selected = stack.layers.find((layer) => layer.number === pr.number);
  return (
    !!selected &&
    selected.state === pr.state.toLowerCase() &&
    selected.isDraft === !!pr.isDraft &&
    selected.headSha.toLowerCase() === pr.headSha?.toLowerCase()
  );
}
