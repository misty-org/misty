//! What an agent does with a pull request or an issue of GitHub and GitLab, beside opening, reading and merging one.

use serde_json::{json, Value};

use super::row;
use crate::tools::action_id::ActionId;
use crate::tools::catalog::{ActionExecution, ActionHome, ActionSpec, Permission, ReadSensitivity};
use crate::tools::permits::{Page, READ};

steps! {
    /// Every step the computer does with the owner's own `gh` or `glab`.
    ForgeStep {
        PrDiff => ("forge", "pr_diff"),
        PrChecks => ("forge", "pr_checks"),
        CheckLog => ("forge", "check_log"),
        ChecksRerun => ("forge", "checks_rerun"),
        PrComment => ("forge", "pr_comment"),
        PrThreads => ("forge", "pr_threads"),
        PrReply => ("forge", "pr_reply"),
        PrResolve => ("forge", "pr_resolve"),
        PrLineComment => ("forge", "pr_line_comment"),
        PrUpdate => ("forge", "pr_update"),
        PrReady => ("forge", "pr_ready"),
        PrClose => ("forge", "pr_close"),
        PrReopen => ("forge", "pr_reopen"),
        PrReviewers => ("forge", "pr_reviewers"),
        IssueUpdate => ("forge", "issue_update"),
    }
}

/// Changes something there without saying anything.
const CHANGES: Permission = Permission::Rule(Page::MyWork, "push");

const fn step(step: ForgeStep, title: &'static str, summary: &'static str) -> ActionSpec {
    row(
        ActionId::ForgeStep(step),
        step.names(),
        title,
        summary,
        ActionHome::Host,
        ActionExecution::HostLocal,
    )
    .under(Permission::Rule(Page::MyWork, READ))
}

pub(super) const SPECS: &[ActionSpec] = {
    use ForgeStep::*;
    use ReadSensitivity::Outside;
    &[
        step(PrDiff, "Read pull request changes", "Read what a pull request changes, all of it or one file").looks(Outside).for_bots().takes(&["projectId", "number", "path"], &["number"]),
        step(PrChecks, "Show pull request checks", "List the checks of a pull request and how each went").looks(Outside).for_bots().takes(&["projectId", "number"], &["number"]),
        step(CheckLog, "Read check log", "Read the end of what a check wrote, for one that failed").looks(Outside).for_bots().takes(&["projectId", "jobId"], &["jobId"]),
        step(ChecksRerun, "Run failed checks again", "Run the failed checks of a run again").reaches_others().under(CHANGES).takes(&["projectId", "runId"], &["runId"]),
        step(PrComment, "Comment on pull request", "Post a comment on a pull request").says_for_owner().for_bots().takes(&["projectId", "number", "body"], &["number", "body"]),
        step(PrThreads, "List review threads", "List what reviewers wrote on lines of a pull request, and whether each is resolved").looks(Outside).for_bots().takes(&["projectId", "number"], &["number"]),
        step(PrReply, "Reply to review thread", "Answer in a review thread").says_for_owner().for_bots().takes(&["projectId", "number", "threadId", "body"], &["number", "threadId", "body"]),
        step(PrResolve, "Resolve review thread", "Mark a review thread as resolved, or open it again with resolved false").reaches_others().under(CHANGES).repeats().takes(&["projectId", "number", "threadId", "resolved"], &["number", "threadId"]),
        step(PrLineComment, "Comment on a line", "Start a review thread on a line that a pull request changes").says_for_owner().takes(&["projectId", "number", "path", "line", "side", "body"], &["number", "path", "line", "body"]),
        step(PrUpdate, "Change pull request", "Change the title, text, base branch, labels or assignees of a pull request. Labels and assignees replace the ones it has").says_for_owner().repeats().takes(&["projectId", "number", "title", "body", "base", "labels", "assignees"], &["number"]),
        step(PrReady, "Mark pull request ready", "Say that a draft is ready for review, or make it a draft again with draft true").reaches_others().under(CHANGES).repeats().takes(&["projectId", "number", "draft"], &["number"]),
        step(PrClose, "Close pull request", "Close a pull request without merging it").reaches_others().under(CHANGES).repeats().takes(&["projectId", "number"], &["number"]),
        step(PrReopen, "Open pull request again", "Open a closed pull request again").reaches_others().under(CHANGES).repeats().takes(&["projectId", "number"], &["number"]),
        step(PrReviewers, "Choose reviewers", "Ask people to review a pull request, or take the request back").reaches_others().under(CHANGES).repeats().takes(&["projectId", "number", "add", "remove"], &["number"]),
        step(IssueUpdate, "Change issue", "Change the title, text, state, labels or assignees of an issue. Labels and assignees replace the ones it has").says_for_owner().repeats().takes(&["projectId", "number", "title", "body", "state", "labels", "assignees"], &["number"]),
    ]
};

fn names(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "maxItems": 50, "description": about })
}

pub(super) fn field(step: ForgeStep, field: &str) -> Option<Value> {
    use ForgeStep as F;
    Some(match (step, field) {
        (F::PrDiff, "path") => {
            json!({ "type": "string", "description": "One changed file. Left out, all of them" })
        }
        (F::CheckLog, "jobId") => {
            json!({ "type": "string", "description": "From forge_pr_checks" })
        }
        (F::ChecksRerun, "runId") => {
            json!({ "type": "string", "description": "From forge_pr_checks" })
        }
        (F::PrReply | F::PrResolve, "threadId") => {
            json!({ "type": "string", "description": "From forge_pr_threads" })
        }
        (F::PrLineComment, "side") => json!({
            "type": "string", "enum": ["new", "old"],
            "description": "Whether the line number is of the file after the change, which it is if left out, or before",
        }),
        (F::IssueUpdate, "state") => json!({ "type": "string", "enum": ["open", "closed"] }),
        (F::PrReviewers, "add" | "remove") => names("Usernames"),
        (_, "labels") => names("Every label it should have"),
        (_, "assignees") => names("The username of everyone it should be given to"),
        _ => return None,
    })
}
