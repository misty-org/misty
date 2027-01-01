//! What GitHub's and GitLab's own programs are asked for the steps of `tools/more/forge.rs`. Everything that is written
//! goes in as JSON on their input, so no word of it can be taken for a flag or a file's name.

use serde_json::{json, Map, Value};

use crate::tools::ForgeStep as Step;

/// The most of a diff or a log that is answered.
const MOST_TEXT: usize = 120_000;

const THREADS: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) { pullRequest(number: $number) {
    reviewThreads(first: 100) { nodes {
      id isResolved isOutdated path line
      comments(first: 50) { nodes { author { login } body url createdAt } }
    } }
  } }
}";
const REPLY: &str = "mutation($thread: ID!, $body: String!) {
  addPullRequestReviewThreadReply(input: { pullRequestReviewThreadId: $thread, body: $body }) { comment { url } }
}";
const RESOLVE: &str = "mutation($thread: ID!) {
  resolveReviewThread(input: { threadId: $thread }) { thread { id isResolved } }
}";
const UNRESOLVE: &str = "mutation($thread: ID!) {
  unresolveReviewThread(input: { threadId: $thread }) { thread { id isResolved } }
}";

/// Runs `gh` or `glab` with these words and this input, and gives what it wrote.
pub(crate) type Run<'a> = &'a dyn Fn(&[&str], Option<&Value>) -> Result<String, String>;

pub(crate) struct Forge<'a> {
    pub(crate) gitlab: bool,
    pub(crate) run: Run<'a>,
}

fn text<'a>(args: &'a Value, field: &str) -> &'a str {
    args[field].as_str().map(str::trim).unwrap_or_default()
}

/// An ID that goes into an address, so nothing but letters, digits, `_`, `-` and `=` may be in it.
fn id<'a>(args: &'a Value, field: &str) -> Result<&'a str, String> {
    let id = text(args, field);
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"_-=".contains(&byte);
    if id.is_empty() || id.starts_with('-') || !id.bytes().all(plain) {
        return Err(format!(
            "That is no {field} forge_pr_checks or forge_pr_threads gave."
        ));
    }
    Ok(id)
}

fn names(args: &Value, field: &str) -> Option<Vec<String>> {
    let list = args[field].as_array()?;
    let names = list.iter().filter_map(Value::as_str);
    Some(
        names
            .map(|name| name.trim().trim_start_matches('@').to_owned())
            .collect(),
    )
}

fn parsed(said: &str) -> Value {
    serde_json::from_str(said).unwrap_or_else(|_| json!({ "output": said.trim() }))
}

/// The end of a long text, which is where a log says what went wrong.
fn last_part(text: &str) -> (&str, bool) {
    if text.len() <= MOST_TEXT {
        return (text, false);
    }
    let mut from = text.len() - MOST_TEXT;
    while !text.is_char_boundary(from) {
        from += 1;
    }
    (&text[from..], true)
}

fn first_part(text: &str) -> (&str, bool) {
    if text.len() <= MOST_TEXT {
        return (text, false);
    }
    let mut to = MOST_TEXT;
    while !text.is_char_boundary(to) {
        to -= 1;
    }
    (&text[..to], true)
}

/// The files of a diff, each with its part of it.
fn files_of(diff: &str) -> Vec<(&str, &str)> {
    let mut starts: Vec<usize> = diff
        .match_indices("\ndiff --git ")
        .map(|(at, _)| at + 1)
        .collect();
    if diff.starts_with("diff --git ") {
        starts.insert(0, 0);
    }
    let ends = starts.iter().skip(1).copied().chain([diff.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(&from, to)| {
            let part = &diff[from..to];
            let line = part.lines().next().unwrap_or_default();
            let name = line.rsplit_once(" b/").map_or(line, |(_, name)| name);
            (name.trim_end_matches('"'), part)
        })
        .collect()
}

/// The run and the job in the address of a check of GitHub Actions.
fn ids_in(link: &str) -> (Option<&str>, Option<&str>) {
    let after = |word: &str| {
        let (_, rest) = link.split_once(word)?;
        let id = rest.split(['/', '?', '#']).next()?;
        (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())).then_some(id)
    };
    (after("/actions/runs/"), after("/job/"))
}

impl Forge<'_> {
    fn api(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let mut words = vec!["api", "--method", method];
        if body.is_some() {
            words.extend(["--header", "Content-Type: application/json", "--input", "-"]);
        }
        words.push(path);
        (self.run)(&words, body).map(|said| parsed(&said))
    }

    fn graph(&self, query: &str, variables: Value) -> Result<Value, String> {
        let asked = json!({ "query": query, "variables": variables });
        let said = self.api("POST", "graphql", Some(&asked))?;
        match said["errors"][0]["message"].as_str() {
            Some(why) => Err(format!("GitHub refused: {why}")),
            None => Ok(said["data"].clone()),
        }
    }

    /// The number of each GitLab user, which it asks for instead of a name.
    fn user_ids(&self, names: &[String]) -> Result<Vec<Value>, String> {
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte);
        names
            .iter()
            .map(|name| {
                let found = if !name.is_empty() && name.bytes().all(plain) {
                    self.api("GET", &format!("users?username={name}"), None)?
                } else {
                    Value::Null
                };
                let id = found[0]["id"].clone();
                if id.is_null() {
                    return Err(format!("GitLab has nobody called \"{name}\"."));
                }
                Ok(id)
            })
            .collect()
    }

    fn checks(&self, number: &str) -> Result<Value, String> {
        if self.gitlab {
            let path = format!("projects/:fullpath/merge_requests/{number}/pipelines");
            let pipelines = self.api("GET", &path, None)?;
            let Some(run) = pipelines[0]["id"].as_u64() else {
                return Ok(json!({ "checks": [] }));
            };
            let path = format!("projects/:fullpath/pipelines/{run}/jobs?per_page=100");
            let jobs = self.api("GET", &path, None)?;
            let checks: Vec<Value> = jobs
                .as_array()
                .into_iter()
                .flatten()
                .map(|job| {
                    json!({
                        "name": job["name"], "state": job["status"], "link": job["web_url"],
                        "runId": run.to_string(), "jobId": job["id"].to_string(),
                    })
                })
                .collect();
            return Ok(json!({ "checks": checks }));
        }
        let fields = "name,state,bucket,link,workflow,description";
        let said = match (self.run)(&["pr", "checks", number, "--json", fields], None) {
            Err(why) if why.contains("no checks reported") => "[]".to_owned(),
            said => said?,
        };
        let mut checks = parsed(&said);
        for check in checks.as_array_mut().into_iter().flatten() {
            let link = check["link"].as_str().unwrap_or_default().to_owned();
            let (run, job) = ids_in(&link);
            if let Some(run) = run {
                check["runId"] = json!(run);
            }
            if let Some(job) = job {
                check["jobId"] = json!(job);
            }
        }
        Ok(json!({ "checks": checks }))
    }

    fn threads(&self, number: &str) -> Result<Value, String> {
        if self.gitlab {
            let path =
                format!("projects/:fullpath/merge_requests/{number}/discussions?per_page=100");
            let found = self.api("GET", &path, None)?;
            let threads: Vec<Value> = found
                .as_array()
                .into_iter()
                .flatten()
                .filter(|thread| thread["notes"][0]["resolvable"] == true)
                .map(|thread| {
                    let notes = thread["notes"].as_array().cloned().unwrap_or_default();
                    let place = &notes[0]["position"];
                    let comments: Vec<Value> = notes
                        .iter()
                        .map(|note| {
                            json!({
                                "author": note["author"]["username"], "body": note["body"],
                                "createdAt": note["created_at"],
                            })
                        })
                        .collect();
                    json!({
                        "threadId": thread["id"], "resolved": notes[0]["resolved"],
                        "path": place["new_path"], "line": place["new_line"],
                        "comments": comments,
                    })
                })
                .collect();
            return Ok(json!({ "threads": threads }));
        }
        let (owner, name) = self.repository()?;
        let number: u64 = number.parse().unwrap_or_default();
        let asked = json!({ "owner": owner, "name": name, "number": number });
        let found = self.graph(THREADS, asked)?;
        let nodes = &found["repository"]["pullRequest"]["reviewThreads"]["nodes"];
        let threads: Vec<Value> = nodes
            .as_array()
            .into_iter()
            .flatten()
            .map(|thread| {
                json!({
                    "threadId": thread["id"], "resolved": thread["isResolved"],
                    "outdated": thread["isOutdated"], "path": thread["path"],
                    "line": thread["line"], "comments": thread["comments"]["nodes"],
                })
            })
            .collect();
        Ok(json!({ "threads": threads }))
    }

    fn repository(&self) -> Result<(String, String), String> {
        let said = (self.run)(&["repo", "view", "--json", "nameWithOwner"], None)?;
        let found = parsed(&said);
        let (owner, name) = found["nameWithOwner"]
            .as_str()
            .and_then(|whole| whole.split_once('/'))
            .ok_or("GitHub didn't say which repository this is.")?;
        Ok((owner.to_owned(), name.to_owned()))
    }

    fn line_comment(&self, number: &str, args: &Value, body: &str) -> Result<Value, String> {
        let (path, line) = (
            text(args, "path"),
            args["line"].as_u64().unwrap_or_default(),
        );
        if path.is_empty() || line == 0 {
            return Err("Say which file with path and which line with line.".into());
        }
        let old = text(args, "side") == "old";
        if self.gitlab {
            let request = format!("projects/:fullpath/merge_requests/{number}");
            let refs = self.api("GET", &request, None)?["diff_refs"].clone();
            let mut position = json!({
                "position_type": "text", "base_sha": refs["base_sha"],
                "head_sha": refs["head_sha"], "start_sha": refs["start_sha"],
                "old_path": path, "new_path": path,
            });
            position[if old { "old_line" } else { "new_line" }] = json!(line);
            let asked = json!({ "body": body, "position": position });
            return self.api("POST", &format!("{request}/discussions"), Some(&asked));
        }
        let head = parsed(&(self.run)(
            &["pr", "view", number, "--json", "headRefOid"],
            None,
        )?);
        let asked = json!({
            "body": body, "path": path, "line": line, "commit_id": head["headRefOid"],
            "side": if old { "LEFT" } else { "RIGHT" },
        });
        let made = self.api(
            "POST",
            &format!("repos/{{owner}}/{{repo}}/pulls/{number}/comments"),
            Some(&asked),
        )?;
        Ok(json!({ "url": made["html_url"] }))
    }

    /// Changes only what was given. A pull request's labels and assignees are those of its issue on GitHub.
    fn update(&self, number: &str, args: &Value, request: bool) -> Result<Value, String> {
        let (mut own, mut shared) = (Map::new(), Map::new());
        let said = |field: &str| args[field].as_str();
        if let Some(title) = said("title")
            .map(str::trim)
            .filter(|title| !title.is_empty())
        {
            own.insert("title".into(), json!(title));
        }
        if let Some(body) = said("body") {
            let field = if self.gitlab { "description" } else { "body" };
            own.insert(field.into(), json!(body));
        }
        if let Some(base) = said("base")
            .map(str::trim)
            .filter(|base| request && !base.is_empty())
        {
            let field = if self.gitlab { "target_branch" } else { "base" };
            own.insert(field.into(), json!(base));
        }
        if let Some(state) = said("state").filter(|_| !request) {
            match (self.gitlab, state) {
                (false, state) => own.insert("state".into(), json!(state)),
                (true, "closed") => own.insert("state_event".into(), json!("close")),
                (true, _) => own.insert("state_event".into(), json!("reopen")),
            };
        }
        if let Some(labels) = names(args, "labels") {
            let labels = if self.gitlab {
                json!(labels.join(","))
            } else {
                json!(labels)
            };
            shared.insert("labels".into(), labels);
        }
        if let Some(people) = names(args, "assignees") {
            if self.gitlab {
                // No one is the number 0 for GitLab.
                let mut ids = self.user_ids(&people)?;
                if ids.is_empty() {
                    ids.push(json!(0));
                }
                shared.insert("assignee_ids".into(), json!(ids));
            } else {
                shared.insert("assignees".into(), json!(people));
            }
        }
        if own.is_empty() && shared.is_empty() {
            return Err("Say what to change.".into());
        }
        if self.gitlab {
            own.append(&mut shared);
            let kind = if request { "merge_requests" } else { "issues" };
            let path = format!("projects/:fullpath/{kind}/{number}");
            let made = self.api("PUT", &path, Some(&Value::Object(own)))?;
            return Ok(json!({ "changed": true, "url": made["web_url"] }));
        }
        let mut made = Value::Null;
        if !request {
            own.append(&mut shared);
        }
        for (kind, change) in [
            (if request { "pulls" } else { "issues" }, own),
            ("issues", shared),
        ] {
            if !change.is_empty() {
                let path = format!("repos/{{owner}}/{{repo}}/{kind}/{number}");
                made = self.api("PATCH", &path, Some(&Value::Object(change)))?;
            }
        }
        Ok(json!({ "changed": true, "url": made["html_url"] }))
    }

    fn reviewers(&self, number: &str, args: &Value) -> Result<Value, String> {
        let add = names(args, "add").unwrap_or_default();
        let remove = names(args, "remove").unwrap_or_default();
        if add.is_empty() && remove.is_empty() {
            return Err("Say who with add or remove.".into());
        }
        if self.gitlab {
            let path = format!("projects/:fullpath/merge_requests/{number}");
            let now = self.api("GET", &path, None)?;
            let gone = self.user_ids(&remove)?;
            let mut ids: Vec<Value> = now["reviewers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|person| person["id"].clone())
                .filter(|id| !gone.contains(id))
                .collect();
            for id in self.user_ids(&add)? {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            if ids.is_empty() {
                ids.push(json!(0));
            }
            self.api("PUT", &path, Some(&json!({ "reviewer_ids": ids })))?;
        } else {
            let path = format!("repos/{{owner}}/{{repo}}/pulls/{number}/requested_reviewers");
            for (method, people) in [("POST", &add), ("DELETE", &remove)] {
                if people.is_empty() {
                    continue;
                }
                // A team is written as org/team, and GitHub wants the team's own name.
                let (teams, people): (Vec<&String>, Vec<&String>) =
                    people.iter().partition(|name| name.contains('/'));
                let teams: Vec<&str> = teams
                    .iter()
                    .filter_map(|name| name.rsplit('/').next())
                    .collect();
                let asked = json!({ "reviewers": people, "team_reviewers": teams });
                self.api(method, &path, Some(&asked))?;
            }
        }
        Ok(json!({ "added": add, "removed": remove }))
    }

    pub(crate) fn act(&self, step: Step, args: &Value) -> Result<Value, String> {
        let number = args["number"].as_u64().unwrap_or_default();
        if number == 0 && !matches!(step, Step::CheckLog | Step::ChecksRerun) {
            return Err("Say which one with a positive number.".into());
        }
        let number = number.to_string();
        let number = number.as_str();
        let body = args["body"].as_str().unwrap_or_default();
        let speaks = matches!(step, Step::PrComment | Step::PrReply | Step::PrLineComment);
        if speaks && body.trim().is_empty() {
            return Err("Say what to write in body.".into());
        }
        let request = format!("projects/:fullpath/merge_requests/{number}");
        let did = |words: &[&str]| {
            let said = (self.run)(words, None)?;
            Ok(json!({ "done": true, "output": said.trim() }))
        };
        match step {
            Step::PrDiff => {
                let diff = if self.gitlab {
                    (self.run)(&["mr", "diff", number, "--raw"], None)?
                } else {
                    (self.run)(&["pr", "diff", number], None)?
                };
                let files = files_of(&diff);
                let path = text(args, "path");
                let wanted = match path {
                    "" => diff.as_str(),
                    path => files
                        .iter()
                        .find(|(name, _)| *name == path)
                        .map(|(_, part)| *part)
                        .ok_or_else(|| format!("The pull request doesn't change {path}."))?,
                };
                let (shown, cut) = first_part(wanted);
                let changed: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
                Ok(json!({ "files": changed, "diff": shown, "cut": cut }))
            }
            Step::PrChecks => self.checks(number),
            Step::CheckLog => {
                let job = id(args, "jobId")?;
                let log = if self.gitlab {
                    let path = format!("projects/:fullpath/jobs/{job}/trace");
                    (self.run)(&["api", &path], None)?
                } else {
                    (self.run)(&["run", "view", "--job", job, "--log-failed"], None)?
                };
                let (shown, cut) = last_part(&log);
                Ok(json!({ "log": shown, "cut": cut }))
            }
            Step::ChecksRerun => {
                let run = id(args, "runId")?;
                if self.gitlab {
                    let path = format!("projects/:fullpath/pipelines/{run}/retry");
                    self.api("POST", &path, None)?;
                    return Ok(json!({ "started": true }));
                }
                did(&["run", "rerun", run, "--failed"])
            }
            Step::PrComment => {
                let path = if self.gitlab {
                    format!("{request}/notes")
                } else {
                    format!("repos/{{owner}}/{{repo}}/issues/{number}/comments")
                };
                let made = self.api("POST", &path, Some(&json!({ "body": body })))?;
                Ok(json!({ "posted": true, "url": made["html_url"] }))
            }
            Step::PrThreads => self.threads(number),
            Step::PrReply => {
                let thread = id(args, "threadId")?;
                if self.gitlab {
                    let path = format!("{request}/discussions/{thread}/notes");
                    self.api("POST", &path, Some(&json!({ "body": body })))?;
                    return Ok(json!({ "posted": true }));
                }
                self.graph(REPLY, json!({ "thread": thread, "body": body }))
            }
            Step::PrResolve => {
                let thread = id(args, "threadId")?;
                let resolved = args["resolved"] != false;
                if self.gitlab {
                    let path = format!("{request}/discussions/{thread}?resolved={resolved}");
                    self.api("PUT", &path, None)?;
                } else {
                    let query = if resolved { RESOLVE } else { UNRESOLVE };
                    self.graph(query, json!({ "thread": thread }))?;
                }
                Ok(json!({ "threadId": thread, "resolved": resolved }))
            }
            Step::PrLineComment => self.line_comment(number, args, body),
            Step::PrUpdate => self.update(number, args, true),
            Step::IssueUpdate => self.update(number, args, false),
            Step::PrReviewers => self.reviewers(number, args),
            Step::PrReady => {
                let draft = args["draft"] == true;
                match (self.gitlab, draft) {
                    (true, true) => did(&["mr", "update", number, "--draft"]),
                    (true, false) => did(&["mr", "update", number, "--ready"]),
                    (false, true) => did(&["pr", "ready", number, "--undo"]),
                    (false, false) => did(&["pr", "ready", number]),
                }
            }
            Step::PrClose | Step::PrReopen => {
                let kind = if self.gitlab { "mr" } else { "pr" };
                let what = if matches!(step, Step::PrClose) {
                    "close"
                } else {
                    "reopen"
                };
                did(&[kind, what, number])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// What the program was asked, line by line, when it answers `said` to everything.
    fn asked(
        gitlab: bool,
        step: Step,
        args: Value,
        said: &str,
    ) -> (Vec<String>, Result<Value, String>) {
        let lines = RefCell::new(Vec::new());
        let run = |words: &[&str], input: Option<&Value>| {
            let input = input.map(|input| format!(" < {input}")).unwrap_or_default();
            lines
                .borrow_mut()
                .push(format!("{}{input}", words.join(" ")));
            Ok(said.to_owned())
        };
        let answer = Forge { gitlab, run: &run }.act(step, &args);
        (lines.into_inner(), answer)
    }

    #[test]
    fn a_diff_is_given_by_file() {
        let diff = "diff --git a/one.rs b/one.rs\n+1\ndiff --git a/src/two.rs b/src/two.rs\n-2\n";
        let args = json!({ "number": 4, "path": "src/two.rs" });
        let (lines, answer) = asked(false, Step::PrDiff, args, diff);
        let answer = answer.unwrap();
        assert_eq!(lines, ["pr diff 4"]);
        assert_eq!(answer["files"], json!(["one.rs", "src/two.rs"]));
        assert_eq!(answer["diff"], "diff --git a/src/two.rs b/src/two.rs\n-2\n");
        assert!(asked(
            false,
            Step::PrDiff,
            json!({ "number": 4, "path": "x" }),
            diff
        )
        .1
        .is_err());
    }

    #[test]
    fn a_check_says_which_run_and_job_it_was() {
        let said = r#"[{"name":"test","link":"https://github.com/o/r/actions/runs/12/job/34"}]"#;
        let (_, answer) = asked(false, Step::PrChecks, json!({ "number": 4 }), said);
        let check = &answer.unwrap()["checks"][0];
        assert_eq!(
            (&check["runId"], &check["jobId"]),
            (&json!("12"), &json!("34"))
        );
    }

    #[test]
    fn an_id_never_becomes_a_flag_or_another_address() {
        for bad in ["--web", "1/../../x", "1?a=b", ""] {
            for gitlab in [false, true] {
                let (lines, answer) = asked(gitlab, Step::CheckLog, json!({ "jobId": bad }), "");
                assert!(lines.is_empty() && answer.is_err(), "{bad}");
            }
        }
    }

    #[test]
    fn labels_of_a_pull_request_go_to_its_issue_on_github() {
        let args = json!({ "number": 4, "title": "New", "labels": ["bug"] });
        let (lines, _) = asked(false, Step::PrUpdate, args.clone(), "{}");
        assert!(lines[0].contains("PATCH") && lines[0].contains("pulls/4 < {\"title\":\"New\"}"));
        assert!(lines[1].contains("issues/4 < {\"labels\":[\"bug\"]}"));
        let (lines, _) = asked(true, Step::PrUpdate, args, "{}");
        assert_eq!(lines.len(), 1);
        assert!(asked(false, Step::PrUpdate, json!({ "number": 4 }), "{}")
            .1
            .is_err());
    }

    #[test]
    fn words_that_look_like_a_file_stay_words() {
        let args = json!({ "number": 4, "body": "@/etc/hosts" });
        let (lines, _) = asked(false, Step::PrComment, args, "{}");
        assert!(lines[0].ends_with("< {\"body\":\"@/etc/hosts\"}"));
    }
}
