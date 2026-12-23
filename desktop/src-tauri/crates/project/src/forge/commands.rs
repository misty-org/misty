//! Every command a page can call for pull requests and issues, written once. The desktop makes its
//! commands from this list, and another computer answers from it, so both offer the same.

/// Calls `$use` with the list. A row is the name, the function, what it takes and what it answers.
/// `@caller` marks one that asks who calls.
#[macro_export]
macro_rules! forge_commands {
    ($use:ident) => {
        $use! {
            repo_pr_list [$crate::forge::repo_pr_list]
                (folder: String, state: Option<String>)
                -> Vec<$crate::forge::ForgePullRequest>;
            repo_pr_diff [$crate::forge::repo_pr_diff]
                (folder: String, number: u64)
                -> $crate::forge::GitPatchDiff;
            repo_pr_comment [$crate::forge::repo_pr_comment]
                (folder: String, number: u64, body: String)
                -> String;
            repo_pr_review [$crate::forge::repo_pr_review]
                (folder: String, number: u64, event: String, body: String)
                -> String;
            repo_pr_checkout [$crate::forge::repo_pr_checkout]
                (folder: String, number: u64)
                -> String;
            repo_pr_create [$crate::forge::repo_pr_create]
                (folder: String, title: String, body: String, base: Option<String>, draft: bool)
                -> String;
            repo_pr_merge [$crate::forge::repo_pr_merge]
                (@caller target: Option<$crate::forge::tracker::stacks::Target>, folder: String, number: u64, auto_merge: bool, method: Option<String>, expected_head_sha: Option<String>)
                -> String;
            repo_issue_list [$crate::forge::repo_issue_list]
                (folder: String, state: Option<String>)
                -> Vec<$crate::forge::ForgeIssue>;
            repo_issue_comment [$crate::forge::repo_issue_comment]
                (folder: String, number: u64, body: String)
                -> String;
            repo_issue_set_state [$crate::forge::repo_issue_set_state]
                (folder: String, number: u64, state: String)
                -> String;
            repo_issue_create [$crate::forge::repo_issue_create]
                (folder: String, title: String, body: String, labels: Vec<String>)
                -> String;
            repo_pr_merge_options [$crate::forge::review::repo_pr_merge_options]
                (@caller folder: String)
                -> $crate::forge::Value;
            repo_pr_transition [$crate::forge::review::repo_pr_transition]
                (@caller folder: String, number: u64, action: String)
                -> String;
            repo_pr_threads [$crate::forge::threads::repo_pr_threads]
                (@caller folder: String, target: $crate::forge::threads::Target)
                -> $crate::forge::Value;
            repo_pr_thread_action [$crate::forge::threads::repo_pr_thread_action]
                (@caller folder: String, target: $crate::forge::threads::Target, thread_id: String, action: $crate::forge::threads::Action)
                -> ();
            repo_pr_reaction [$crate::forge::threads::reactions::repo_pr_reaction]
                (@caller folder: String, account: String, remote: String, target: $crate::forge::threads::Target, change: $crate::forge::threads::reactions::Reaction)
                -> ();
            repo_pr_edit_comment [$crate::forge::threads::reactions::edit::repo_pr_edit_comment]
                (@caller folder: String, account: String, remote: String, target: $crate::forge::threads::Target, change: $crate::forge::threads::reactions::edit::Edit)
                -> ();
            repo_pr_viewed_page [$crate::forge::threads::viewed::repo_pr_viewed_page]
                (@caller folder: String, target: $crate::forge::threads::Target)
                -> $crate::forge::threads::viewed::Page;
            repo_pr_set_viewed [$crate::forge::threads::viewed::repo_pr_set_viewed]
                (@caller folder: String, target: $crate::forge::threads::Target, change: $crate::forge::threads::viewed::Change)
                -> ();
            repo_pr_line_comment [$crate::forge::threads::viewed::line_comment::repo_pr_line_comment]
                (@caller folder: String, target: $crate::forge::threads::Target, comment: $crate::forge::threads::viewed::line_comment::Comment)
                -> String;
            repo_tracker_list [$crate::forge::tracker::repo_tracker_list]
                (@caller account: String, folder: Option<String>, remote: Option<String>, kind: $crate::forge::tracker::Kind, filter: $crate::forge::tracker::Filter, cursor: Option<String>, item: Option<$crate::forge::tracker::Item>)
                -> $crate::forge::tracker::TrackerResult;
            repo_pr_check_details [$crate::forge::tracker::checks::repo_pr_check_details]
                (@caller target: $crate::forge::tracker::checks::CheckTarget, job_id: Option<u64>)
                -> $crate::forge::tracker::checks::CheckDetails;
            repo_pr_rerun_check [$crate::forge::tracker::checks::repo_pr_rerun_check]
                (@caller target: $crate::forge::tracker::checks::CheckTarget, job: $crate::forge::tracker::checks::Job, viewer: $crate::forge::tracker::checks::Viewer)
                -> ();
            repo_tracker_fields [$crate::forge::tracker::fields::repo_tracker_fields]
                (@caller target: $crate::forge::tracker::fields::Target, field: $crate::forge::tracker::fields::Field, page: u32)
                -> $crate::forge::tracker::fields::Choices;
            repo_tracker_change_field [$crate::forge::tracker::fields::repo_tracker_change_field]
                (@caller target: $crate::forge::tracker::fields::Target, change: $crate::forge::tracker::fields::Change)
                -> ();
            repo_tracker_details [$crate::forge::tracker::fields::details::repo_tracker_details]
                (@caller target: $crate::forge::tracker::fields::Target, duplicate: Option<u64>)
                -> $crate::forge::tracker::fields::details::Details;
            repo_tracker_update_details [$crate::forge::tracker::fields::details::repo_tracker_update_details]
                (@caller target: $crate::forge::tracker::fields::Target, update: $crate::forge::tracker::fields::details::Update)
                -> ();
            repo_gitlab_discussions [$crate::forge::tracker::fields::gitlab::discussions::repo_gitlab_discussions]
                (@caller target: $crate::forge::tracker::fields::Target, page: u32)
                -> $crate::forge::Value;
            repo_gitlab_discussion_action [$crate::forge::tracker::fields::gitlab::discussions::repo_gitlab_discussion_action]
                (@caller target: $crate::forge::tracker::fields::Target, page: u32, change: $crate::forge::tracker::fields::gitlab::discussions::ThreadChange)
                -> ();
            repo_gitlab_review_files [$crate::forge::tracker::fields::gitlab::discussions::lines::repo_gitlab_review_files]
                (@caller target: $crate::forge::tracker::fields::Target, page: u32)
                -> $crate::forge::Value;
            repo_gitlab_line_comment [$crate::forge::tracker::fields::gitlab::discussions::lines::repo_gitlab_line_comment]
                (@caller target: $crate::forge::tracker::fields::Target, page: u32, comment: $crate::forge::tracker::fields::gitlab::discussions::lines::Comment)
                -> $crate::forge::Value;
            repo_issue_reactions [$crate::forge::tracker::fields::reactions::repo_issue_reactions]
                (@caller target: $crate::forge::tracker::fields::Target)
                -> $crate::forge::Value;
            repo_issue_react [$crate::forge::tracker::fields::reactions::repo_issue_react]
                (@caller target: $crate::forge::tracker::fields::Target, change: $crate::forge::tracker::fields::reactions::Change)
                -> ();
            repo_issue_change_comment [$crate::forge::tracker::fields::reactions::comments::repo_issue_change_comment]
                (@caller target: $crate::forge::tracker::fields::Target, change: $crate::forge::tracker::fields::reactions::comments::Comment)
                -> ();
            repo_github_project [$crate::forge::tracker::projects::repo_github_project]
                (@caller request: $crate::forge::tracker::projects::Request)
                -> $crate::forge::tracker::projects::Page;
            repo_github_change_project_field [$crate::forge::tracker::projects::changes::repo_github_change_project_field]
                (@caller request: $crate::forge::tracker::projects::Request, change: $crate::forge::tracker::projects::changes::Change)
                -> ();
            repo_github_discover_projects [$crate::forge::tracker::projects::discovery::repo_github_discover_projects]
                (@caller account: String, remote: String)
                -> $crate::forge::tracker::projects::discovery::Directory;
            repo_pr_reviewers [$crate::forge::tracker::reviewers::repo_pr_reviewers]
                (@caller target: $crate::forge::tracker::reviewers::Target, page: u32)
                -> $crate::forge::tracker::reviewers::Reviewers;
            repo_pr_change_reviewer [$crate::forge::tracker::reviewers::repo_pr_change_reviewer]
                (@caller target: $crate::forge::tracker::reviewers::Target, page: u32, viewer: $crate::forge::tracker::reviewers::Person, expected: Vec<$crate::forge::tracker::reviewers::Person>, person: $crate::forge::tracker::reviewers::Person, action: $crate::forge::tracker::reviewers::Action)
                -> ();
            repo_pr_stack_read [$crate::forge::tracker::stacks::repo_pr_stack_read]
                (@caller target: $crate::forge::tracker::stacks::Target)
                -> Option<$crate::forge::tracker::stacks::Stack>;
            repo_pr_stack_merge [$crate::forge::tracker::stacks::repo_pr_stack_merge]
                (@caller target: $crate::forge::tracker::stacks::Target, expected: $crate::forge::tracker::stacks::Stack, method: String)
                -> String;
            repo_pr_stack_auto [$crate::forge::tracker::stacks::repo_pr_stack_auto]
                (@caller target: $crate::forge::tracker::stacks::Target, expected: $crate::forge::tracker::stacks::Stack, method: Option<String>, enable: bool)
                -> String;
            repo_pr_stack_rebase [$crate::forge::tracker::stacks::repo_pr_stack_rebase]
                (@caller target: $crate::forge::tracker::stacks::Target, expected: $crate::forge::tracker::stacks::Stack)
                -> String;
            repo_github_issue_templates [$crate::forge::tracker::templates::repo_github_issue_templates]
                (@caller target: $crate::forge::tracker::templates::Target)
                -> $crate::forge::tracker::templates::Page;
            repo_github_create_issue [$crate::forge::tracker::templates::repo_github_create_issue]
                (@caller target: $crate::forge::tracker::templates::Target, draft: $crate::forge::tracker::templates::Draft)
                -> $crate::forge::tracker::templates::Created;
        }
    };
}
