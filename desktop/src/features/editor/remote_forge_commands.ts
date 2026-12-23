/**
 * The pull request and issue commands of a project. On another computer they run with the sign-in
 * it has there. The list is `forge/commands.rs` in the project crate, without GitHub's project
 * boards, which belong to an account rather than a folder.
 */
export const FORGE_COMMANDS = [
  "repo_pr_list",
  "repo_pr_diff",
  "repo_pr_comment",
  "repo_pr_review",
  "repo_pr_checkout",
  "repo_pr_create",
  "repo_pr_merge",
  "repo_issue_list",
  "repo_issue_comment",
  "repo_issue_set_state",
  "repo_issue_create",
  "repo_pr_merge_options",
  "repo_pr_transition",
  "repo_pr_threads",
  "repo_pr_thread_action",
  "repo_pr_reaction",
  "repo_pr_edit_comment",
  "repo_pr_viewed_page",
  "repo_pr_set_viewed",
  "repo_pr_line_comment",
  "repo_tracker_list",
  "repo_pr_check_details",
  "repo_pr_rerun_check",
  "repo_tracker_fields",
  "repo_tracker_change_field",
  "repo_tracker_details",
  "repo_tracker_update_details",
  "repo_gitlab_discussions",
  "repo_gitlab_discussion_action",
  "repo_gitlab_review_files",
  "repo_gitlab_line_comment",
  "repo_issue_reactions",
  "repo_issue_react",
  "repo_issue_change_comment",
  "repo_pr_reviewers",
  "repo_pr_change_reviewer",
  "repo_pr_stack_read",
  "repo_pr_stack_merge",
  "repo_pr_stack_auto",
  "repo_pr_stack_rebase",
  "repo_github_issue_templates",
  "repo_github_create_issue",
] as const;

type Args = Record<string, unknown>;

const isObject = (value: unknown): value is Args =>
  Boolean(value) && typeof value === "object" && !Array.isArray(value);

/** What is sent. The other computer puts in its own folder and account, so neither goes along. */
export function forgeArgs(args: Args): Args {
  const blank = (item: Args): Args => ({
    ...item,
    ...("folder" in item && { folder: "" }),
    ...("account" in item && { account: "" }),
  });
  return Object.fromEntries(
    Object.entries(blank(args)).map(([name, value]) => [
      name,
      isObject(value) ? blank(value) : value,
    ]),
  );
}
