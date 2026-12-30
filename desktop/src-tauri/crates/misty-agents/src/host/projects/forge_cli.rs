//! What GitHub's and GitLab's own command line programs are asked, for each thing an agent can do there.

use crate::tools::ForgeExtraAction as Action;
use serde_json::Value;

const ISSUE: &str = "number,title,state,author,url,body,comments,labels";
const REQUESTS: &str = "number,title,state,isDraft,headRefName,baseRefName,url,author";
const REQUEST: &str =
    "number,title,state,isDraft,headRefName,baseRefName,url,author,body,comments,\
                       reviews,reviewDecision,mergeable,statusCheckRollup";

fn text<'a>(args: &'a Value, field: &str) -> &'a str {
    args[field].as_str().map(str::trim).unwrap_or_default()
}

fn branch<'a>(args: &'a Value, field: &str) -> Result<Option<&'a str>, String> {
    match text(args, field) {
        "" => Ok(None),
        name if name.starts_with('-') => Err("A base branch name can't start with a dash.".into()),
        name => Ok(Some(name)),
    }
}

/// The arguments for `gh`, or for `glab` when the project is on GitLab. A Bot opens drafts only, and never merges.
pub(crate) fn words(
    gitlab: bool,
    action: Action,
    args: &Value,
    is_bot: bool,
) -> Result<Vec<String>, String> {
    let limit = args["limit"]
        .as_u64()
        .unwrap_or(20)
        .clamp(1, 100)
        .to_string();
    let state = match text(args, "state") {
        "" => "open",
        state => state,
    };
    let number = args["number"].as_u64().unwrap_or_default();
    let has_number = !matches!(
        action,
        Action::IssueList | Action::IssueCreate | Action::PrList | Action::PrCreate
    );
    if has_number && number == 0 {
        return Err("Say which one with a positive number.".into());
    }
    let number = number.to_string();
    let title = text(args, "title");
    if matches!(action, Action::IssueCreate | Action::PrCreate) && title.is_empty() {
        return Err("Give it a title.".into());
    }
    let body = args["body"].as_str().unwrap_or_default();
    let event = match text(args, "event") {
        "" => "comment",
        event => event,
    };
    let is_review = matches!(action, Action::PrReview);
    let needs_words = matches!(action, Action::IssueComment) || (is_review && event != "approve");
    if needs_words && body.trim().is_empty() {
        return Err("Say what to write in body.".into());
    }
    if matches!(action, Action::PrMerge) && is_bot {
        return Err("Bots are permanently prohibited from merging pull requests.".into());
    }
    let draft = is_bot || args["draft"] == true;
    let method = match text(args, "method") {
        "" => "squash",
        method => method,
    };

    let mut words: Vec<&str> = Vec::new();
    let (flag, note);
    if gitlab {
        let only = match state {
            "all" => Some("--all"),
            "closed" => Some("--closed"),
            "merged" => Some("--merged"),
            _ => None,
        };
        // An answer to a question GitLab's program would ask in a terminal.
        let description = if body.trim() == "-" { " -" } else { body };
        match action {
            Action::IssueList => {
                words.extend(["issue", "list", "--output", "json", "--per-page", &limit]);
                words.extend(only);
            }
            Action::IssueGet => {
                words.extend(["issue", "view", &number, "--comments", "--output", "json"]);
            }
            Action::IssueCreate => words.extend([
                "issue",
                "create",
                "--title",
                title,
                "--description",
                description,
                "--yes",
            ]),
            Action::PrList => {
                words.extend(["mr", "list", "--output", "json", "--per-page", &limit]);
                words.extend(only);
            }
            Action::PrGet => {
                words.extend(["mr", "view", &number, "--comments", "--output", "json"]);
            }
            Action::PrCreate => {
                words.extend([
                    "mr",
                    "create",
                    "--title",
                    title,
                    "--description",
                    description,
                    "--yes",
                ]);
                if let Some(base) = branch(args, "base")? {
                    words.extend(["--target-branch", base]);
                }
                words.extend(draft.then_some("--draft"));
            }
            Action::PrReview if event == "approve" => {
                if !body.trim().is_empty() {
                    return Err(
                        "GitLab keeps no words with an approval. Post them first with event \
                         comment, then approve without a body."
                            .into(),
                    );
                }
                words.extend(["mr", "approve", &number]);
            }
            Action::PrReview if event == "request-changes" => {
                return Err(
                    "Misty can't ask for changes on GitLab, only comment and approve. Say what has \
                     to change with event comment."
                        .into(),
                );
            }
            // Its own words for a comment differ from one version to the next; this doesn't.
            Action::IssueComment | Action::PrReview => {
                let kind = if is_review {
                    "merge_requests"
                } else {
                    "issues"
                };
                flag = format!("projects/:fullpath/{kind}/{number}/notes");
                note = format!("body={body}");
                words.extend(["api", "--method", "POST", &flag, "--raw-field", &note]);
            }
            Action::PrMerge => {
                words.extend(["mr", "merge", &number, "--yes"]);
                words.extend(match method {
                    "squash" => Some("--squash"),
                    "rebase" => Some("--rebase"),
                    _ => None,
                });
            }
        }
        return Ok(words.into_iter().map(str::to_owned).collect());
    }
    match action {
        Action::IssueList => words.extend([
            "issue",
            "list",
            "--state",
            state,
            "--limit",
            &limit,
            "--json",
            "number,title,state,author,url,labels",
        ]),
        Action::IssueGet => words.extend(["issue", "view", &number, "--json", ISSUE]),
        Action::IssueCreate => words.extend(["issue", "create", "--title", title, "--body", body]),
        Action::IssueComment => words.extend(["issue", "comment", &number, "--body", body]),
        Action::PrList => words.extend([
            "pr", "list", "--state", state, "--limit", &limit, "--json", REQUESTS,
        ]),
        Action::PrGet => words.extend(["pr", "view", &number, "--json", REQUEST]),
        Action::PrCreate => {
            words.extend(["pr", "create", "--title", title, "--body", body]);
            if let Some(base) = branch(args, "base")? {
                words.extend(["--base", base]);
            }
            words.extend(draft.then_some("--draft"));
        }
        Action::PrReview => {
            flag = format!("--{event}");
            words.extend(["pr", "review", &number, &flag]);
            if !body.trim().is_empty() {
                words.extend(["--body", body]);
            }
        }
        Action::PrMerge => {
            flag = format!("--{method}");
            words.extend(["pr", "merge", &number, &flag]);
        }
    }
    Ok(words.into_iter().map(str::to_owned).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asked(gitlab: bool, action: Action, args: Value) -> String {
        words(gitlab, action, &args, false)
            .map(|words| words.join(" "))
            .unwrap_or_else(|why| format!("no: {why}"))
    }

    #[test]
    fn a_list_is_the_one_that_was_asked_for_on_both() {
        let closed = json!({ "state": "closed", "limit": 5 });
        assert!(
            asked(false, Action::IssueList, closed.clone()).contains("--state closed --limit 5")
        );
        assert!(asked(true, Action::IssueList, closed).ends_with("--per-page 5 --closed"));
        assert!(asked(true, Action::PrList, json!({ "state": "merged" })).ends_with("--merged"));
        assert!(asked(true, Action::PrList, json!({ "state": "all" })).ends_with("--all"));
        assert!(asked(true, Action::PrList, json!({})).ends_with("--per-page 20"));
    }

    #[test]
    fn a_merge_is_done_the_way_that_was_asked_for() {
        for (method, on_gitlab) in [
            ("squash", " --squash"),
            ("rebase", " --rebase"),
            ("merge", ""),
        ] {
            let args = json!({ "number": 4, "method": method });
            assert_eq!(
                asked(false, Action::PrMerge, args.clone()),
                format!("pr merge 4 --{method}")
            );
            assert_eq!(
                asked(true, Action::PrMerge, args),
                format!("mr merge 4 --yes{on_gitlab}")
            );
        }
        assert!(words(false, Action::PrMerge, &json!({ "number": 4 }), true).is_err());
    }

    #[test]
    fn a_review_is_never_turned_into_something_else() {
        let changes = json!({ "number": 4, "event": "request-changes", "body": "Rename it" });
        assert_eq!(
            asked(false, Action::PrReview, changes.clone()),
            "pr review 4 --request-changes --body Rename it"
        );
        assert!(
            asked(true, Action::PrReview, changes).starts_with("no: Misty can't ask for changes")
        );
        assert_eq!(
            asked(
                true,
                Action::PrReview,
                json!({ "number": 4, "body": "Fine" })
            ),
            "api --method POST projects/:fullpath/merge_requests/4/notes --raw-field body=Fine"
        );
        assert_eq!(
            asked(
                true,
                Action::PrReview,
                json!({ "number": 4, "event": "approve" })
            ),
            "mr approve 4"
        );
        assert!(asked(false, Action::PrReview, json!({ "number": 4 })).starts_with("no: "));
    }

    #[test]
    fn a_bot_opens_drafts_only() {
        let args = json!({ "title": "Fix", "base": "main", "draft": false });
        for gitlab in [false, true] {
            let by_bot = words(gitlab, Action::PrCreate, &args, true).unwrap();
            assert_eq!(by_bot.last().unwrap(), "--draft");
            assert!(!asked(gitlab, Action::PrCreate, args.clone()).contains("--draft"));
            let odd = json!({ "title": "Fix", "base": "--web" });
            assert!(words(gitlab, Action::PrCreate, &odd, true).is_err());
        }
    }
}
