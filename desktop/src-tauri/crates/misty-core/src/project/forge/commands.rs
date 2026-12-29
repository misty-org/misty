//! Every command a page can call for pull requests and issues, written once. The desktop makes its
//! commands from this list, and another computer answers from it, so both offer the same.

/// Calls `$use` with the list. A row is the name, the function, what it takes and what it answers.
/// `@caller` marks one that asks who calls.
#[macro_export]
macro_rules! forge_commands {
    ($use:ident) => {
        $use! {
            repo_pr_list [$crate::project::forge::repo_pr_list]
                (folder: String, state: Option<String>)
                -> Vec<$crate::project::forge::ForgePullRequest>;
            repo_pr_diff [$crate::project::forge::repo_pr_diff]
                (folder: String, number: u64)
                -> $crate::project::forge::GitPatchDiff;
            repo_pr_comment [$crate::project::forge::repo_pr_comment]
                (folder: String, number: u64, body: String)
                -> String;
            repo_pr_review [$crate::project::forge::repo_pr_review]
                (folder: String, number: u64, event: String, body: String)
                -> String;
            repo_pr_checkout [$crate::project::forge::repo_pr_checkout]
                (folder: String, number: u64)
                -> String;
            repo_pr_create [$crate::project::forge::repo_pr_create]
                (folder: String, title: String, body: String, base: Option<String>, draft: bool)
                -> String;
            repo_pr_merge [$crate::project::forge::repo_pr_merge]
                (@caller target: Option<$crate::project::forge::tracker::stacks::Target>, folder: String, number: u64, auto_merge: bool, method: Option<String>, expected_head_sha: Option<String>)
                -> String;
            repo_issue_list [$crate::project::forge::repo_issue_list]
                (folder: String, state: Option<String>)
                -> Vec<$crate::project::forge::ForgeIssue>;
            repo_issue_comment [$crate::project::forge::repo_issue_comment]
                (folder: String, number: u64, body: String)
                -> String;
            repo_issue_set_state [$crate::project::forge::repo_issue_set_state]
                (folder: String, number: u64, state: String)
                -> String;
            repo_issue_create [$crate::project::forge::repo_issue_create]
                (folder: String, title: String, body: String, labels: Vec<String>)
                -> String;
            repo_pr_merge_options [$crate::project::forge::review::repo_pr_merge_options]
                (@caller folder: String)
                -> $crate::project::forge::Value;
            repo_pr_transition [$crate::project::forge::review::repo_pr_transition]
                (@caller folder: String, number: u64, action: String)
                -> String;
            repo_pr_threads [$crate::project::forge::threads::repo_pr_threads]
                (@caller folder: String, target: $crate::project::forge::threads::Target)
                -> $crate::project::forge::Value;
            repo_pr_thread_action [$crate::project::forge::threads::repo_pr_thread_action]
                (@caller folder: String, target: $crate::project::forge::threads::Target, thread_id: String, action: $crate::project::forge::threads::Action)
                -> ();
            repo_pr_reaction [$crate::project::forge::threads::reactions::repo_pr_reaction]
                (@caller folder: String, account: String, remote: String, target: $crate::project::forge::threads::Target, change: $crate::project::forge::threads::reactions::Reaction)
                -> ();
            repo_pr_edit_comment [$crate::project::forge::threads::reactions::edit::repo_pr_edit_comment]
                (@caller folder: String, account: String, remote: String, target: $crate::project::forge::threads::Target, change: $crate::project::forge::threads::reactions::edit::Edit)
                -> ();
            repo_pr_viewed_page [$crate::project::forge::threads::viewed::repo_pr_viewed_page]
                (@caller folder: String, target: $crate::project::forge::threads::Target)
                -> $crate::project::forge::threads::viewed::Page;
            repo_pr_set_viewed [$crate::project::forge::threads::viewed::repo_pr_set_viewed]
                (@caller folder: String, target: $crate::project::forge::threads::Target, change: $crate::project::forge::threads::viewed::Change)
                -> ();
            repo_pr_line_comment [$crate::project::forge::threads::viewed::line_comment::repo_pr_line_comment]
                (@caller folder: String, target: $crate::project::forge::threads::Target, comment: $crate::project::forge::threads::viewed::line_comment::Comment)
                -> String;
            repo_tracker_list [$crate::project::forge::tracker::repo_tracker_list]
                (@caller account: String, folder: Option<String>, remote: Option<String>, kind: $crate::project::forge::tracker::Kind, filter: $crate::project::forge::tracker::Filter, cursor: Option<String>, item: Option<$crate::project::forge::tracker::Item>)
                -> $crate::project::forge::tracker::TrackerResult;
            repo_pr_check_details [$crate::project::forge::tracker::checks::repo_pr_check_details]
                (@caller target: $crate::project::forge::tracker::checks::CheckTarget, job_id: Option<u64>)
                -> $crate::project::forge::tracker::checks::CheckDetails;
            repo_pr_rerun_check [$crate::project::forge::tracker::checks::repo_pr_rerun_check]
                (@caller target: $crate::project::forge::tracker::checks::CheckTarget, job: $crate::project::forge::tracker::checks::Job, viewer: $crate::project::forge::tracker::checks::Viewer)
                -> ();
            repo_tracker_fields [$crate::project::forge::tracker::fields::repo_tracker_fields]
                (@caller target: $crate::project::forge::tracker::fields::Target, field: $crate::project::forge::tracker::fields::Field, page: u32)
                -> $crate::project::forge::tracker::fields::Choices;
            repo_tracker_change_field [$crate::project::forge::tracker::fields::repo_tracker_change_field]
                (@caller target: $crate::project::forge::tracker::fields::Target, change: $crate::project::forge::tracker::fields::Change)
                -> ();
            repo_tracker_details [$crate::project::forge::tracker::fields::details::repo_tracker_details]
                (@caller target: $crate::project::forge::tracker::fields::Target, duplicate: Option<u64>)
                -> $crate::project::forge::tracker::fields::details::Details;
            repo_tracker_update_details [$crate::project::forge::tracker::fields::details::repo_tracker_update_details]
                (@caller target: $crate::project::forge::tracker::fields::Target, update: $crate::project::forge::tracker::fields::details::Update)
                -> ();
            repo_gitlab_discussions [$crate::project::forge::tracker::fields::gitlab::discussions::repo_gitlab_discussions]
                (@caller target: $crate::project::forge::tracker::fields::Target, page: u32)
                -> $crate::project::forge::Value;
            repo_gitlab_discussion_action [$crate::project::forge::tracker::fields::gitlab::discussions::repo_gitlab_discussion_action]
                (@caller target: $crate::project::forge::tracker::fields::Target, page: u32, change: $crate::project::forge::tracker::fields::gitlab::discussions::ThreadChange)
                -> ();
            repo_gitlab_review_files [$crate::project::forge::tracker::fields::gitlab::discussions::lines::repo_gitlab_review_files]
                (@caller target: $crate::project::forge::tracker::fields::Target, page: u32)
                -> $crate::project::forge::Value;
            repo_gitlab_line_comment [$crate::project::forge::tracker::fields::gitlab::discussions::lines::repo_gitlab_line_comment]
                (@caller target: $crate::project::forge::tracker::fields::Target, page: u32, comment: $crate::project::forge::tracker::fields::gitlab::discussions::lines::Comment)
                -> $crate::project::forge::Value;
            repo_issue_reactions [$crate::project::forge::tracker::fields::reactions::repo_issue_reactions]
                (@caller target: $crate::project::forge::tracker::fields::Target)
                -> $crate::project::forge::Value;
            repo_issue_react [$crate::project::forge::tracker::fields::reactions::repo_issue_react]
                (@caller target: $crate::project::forge::tracker::fields::Target, change: $crate::project::forge::tracker::fields::reactions::Change)
                -> ();
            repo_issue_change_comment [$crate::project::forge::tracker::fields::reactions::comments::repo_issue_change_comment]
                (@caller target: $crate::project::forge::tracker::fields::Target, change: $crate::project::forge::tracker::fields::reactions::comments::Comment)
                -> ();
            repo_github_project [$crate::project::forge::tracker::projects::repo_github_project]
                (@caller request: $crate::project::forge::tracker::projects::Request)
                -> $crate::project::forge::tracker::projects::Page;
            repo_github_change_project_field [$crate::project::forge::tracker::projects::changes::repo_github_change_project_field]
                (@caller request: $crate::project::forge::tracker::projects::Request, change: $crate::project::forge::tracker::projects::changes::Change)
                -> ();
            repo_github_discover_projects [$crate::project::forge::tracker::projects::discovery::repo_github_discover_projects]
                (@caller account: String, remote: String)
                -> $crate::project::forge::tracker::projects::discovery::Directory;
            repo_pr_reviewers [$crate::project::forge::tracker::reviewers::repo_pr_reviewers]
                (@caller target: $crate::project::forge::tracker::reviewers::Target, page: u32)
                -> $crate::project::forge::tracker::reviewers::Reviewers;
            repo_pr_change_reviewer [$crate::project::forge::tracker::reviewers::repo_pr_change_reviewer]
                (@caller target: $crate::project::forge::tracker::reviewers::Target, page: u32, viewer: $crate::project::forge::tracker::reviewers::Person, expected: Vec<$crate::project::forge::tracker::reviewers::Person>, person: $crate::project::forge::tracker::reviewers::Person, action: $crate::project::forge::tracker::reviewers::Action)
                -> ();
            repo_pr_stack_read [$crate::project::forge::tracker::stacks::repo_pr_stack_read]
                (@caller target: $crate::project::forge::tracker::stacks::Target)
                -> Option<$crate::project::forge::tracker::stacks::Stack>;
            repo_pr_stack_merge [$crate::project::forge::tracker::stacks::repo_pr_stack_merge]
                (@caller target: $crate::project::forge::tracker::stacks::Target, expected: $crate::project::forge::tracker::stacks::Stack, method: String)
                -> String;
            repo_pr_stack_auto [$crate::project::forge::tracker::stacks::repo_pr_stack_auto]
                (@caller target: $crate::project::forge::tracker::stacks::Target, expected: $crate::project::forge::tracker::stacks::Stack, method: Option<String>, enable: bool)
                -> String;
            repo_pr_stack_rebase [$crate::project::forge::tracker::stacks::repo_pr_stack_rebase]
                (@caller target: $crate::project::forge::tracker::stacks::Target, expected: $crate::project::forge::tracker::stacks::Stack)
                -> String;
            repo_github_issue_templates [$crate::project::forge::tracker::templates::repo_github_issue_templates]
                (@caller target: $crate::project::forge::tracker::templates::Target)
                -> $crate::project::forge::tracker::templates::Page;
            repo_github_create_issue [$crate::project::forge::tracker::templates::repo_github_create_issue]
                (@caller target: $crate::project::forge::tracker::templates::Target, draft: $crate::project::forge::tracker::templates::Draft)
                -> $crate::project::forge::tracker::templates::Created;
        }
    };
}
