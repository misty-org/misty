//! GitHub: pull requests, their reviews and their checks. Every question carries the tag of the last answer, so one
//! that has nothing new costs nothing.

use serde_json::{json, Map, Value};

use super::requests::{service_now, set_clock, since, Trouble};
use super::{clip, same_name, time_of, Happened, Inner, Seen, Trigger, Who};

const HOST: &str = "https://api.github.com";
const MOST_REPOSITORIES: usize = 10;
/// The open pull requests whose checks are followed, the last changed ones first.
const MOST_OPEN: usize = 20;
const MOST_HEADS: usize = 400;
const PAGE: usize = 50;
const MOST_PAGES: usize = 4;

/// Refuses what isn't a repository's name, because it becomes part of an address.
pub(super) fn check(repositories: &[String]) -> Result<(), String> {
    let part = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || matches!(char, '-' | '_' | '.'))
    };
    for name in repositories {
        let fits = matches!(name.split_once('/'), Some((owner, repository)) if part(owner) && part(repository));
        if !fits {
            return Err(format!(
                "{name} isn't a repository. Write it as owner/name."
            ));
        }
    }
    if repositories.len() > MOST_REPOSITORIES {
        return Err(format!(
            "At most {MOST_REPOSITORIES} repositories fit in one block."
        ));
    }
    Ok(())
}

struct Asking<'a> {
    inner: &'a Inner,
    account: &'a str,
    token: &'a str,
}

impl Asking<'_> {
    async fn get(
        &self,
        path: &str,
        etag: Option<&str>,
    ) -> Result<super::requests::Answer, Trouble> {
        let mut headers = json!({
            "Accept": "application/vnd.github+json",
            "Authorization": format!("Bearer {}", self.token),
            "X-GitHub-Api-Version": "2022-11-28",
        });
        if let Some(etag) = etag {
            headers["If-None-Match"] = json!(etag);
        }
        let asked = json!({ "url": format!("{HOST}{path}"), "headers": headers });
        self.inner.ask_service(self.account, "GitHub", asked).await
    }

    /// What is there, or nothing when the key may not see it.
    async fn read(&self, path: &str) -> Result<Option<Value>, Trouble> {
        let answer = self.get(path, None).await?;
        Ok((answer.status == 200).then_some(answer.body))
    }

    /// Who pushed a commit to a branch, and when. The name in the commit itself can be made up, so it never counts.
    /// `asked` is the repository the block follows. A fork the key can't look into answers nothing.
    async fn pushed(
        &self,
        asked: &str,
        repository: &str,
        branch: &str,
        commit: &str,
    ) -> Result<Option<(Option<String>, i64)>, Trouble> {
        if check(&[repository.to_owned()]).is_err() {
            return Ok(None);
        }
        let name: String =
            url::form_urlencoded::byte_serialize(format!("refs/heads/{branch}").as_bytes())
                .collect();
        let found = self
            .read(&format!(
                "/repos/{repository}/activity?ref={name}&per_page=100"
            ))
            .await?;
        if found.is_none() && same_name(asked, repository) {
            return Err(Trouble::Failed(format!(
                "GitHub didn't say who pushed to {repository}. Let the key read its contents."
            )));
        }
        Ok(found
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|each| each["after"] == commit)
            .map(|each| {
                let actor = each["actor"]["login"].as_str().map(str::to_owned);
                (actor, time_of(&each["timestamp"]))
            }))
    }
}

fn who(login: Option<&str>, me: &str) -> Who {
    match login.filter(|login| !login.is_empty()) {
        Some(login) if login.eq_ignore_ascii_case(me) => Who::Owner,
        Some(login) => Who::Person(vec![login.to_owned()]),
        None => Who::Unknown,
    }
}

fn labels(pull: &Value) -> Vec<String> {
    pull["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|label| label["name"].as_str().map(str::to_owned))
        .collect()
}

fn wanted(trigger: &Trigger, pull: &Value) -> bool {
    let (base, label) = (trigger.text("base"), trigger.text("label"));
    (base.is_empty() || pull["base"]["ref"] == base)
        && (label.is_empty() || labels(pull).iter().any(|name| same_name(name, label)))
}

/// What the block answers with about a pull request.
fn told(event: &str, repository: &str, pull: &Value) -> Value {
    json!({
        "event": event,
        "repository": repository,
        "number": pull["number"],
        "title": pull["title"],
        "body": clip(pull["body"].as_str().unwrap_or_default(), 20_000),
        "author": pull["user"]["login"],
        "url": pull["html_url"],
        "branch": pull["head"]["ref"],
        "base": pull["base"]["ref"],
        "commit": pull["head"]["sha"],
        "labels": labels(pull),
        "draft": pull["draft"],
    })
}

fn happened(
    key: String,
    at: i64,
    words: &str,
    who: Who,
    repository: &str,
    pull: &Value,
    output: Value,
) -> Happened {
    let number = pull["number"].as_i64().unwrap_or(0);
    let title = pull["title"].as_str().unwrap_or_default();
    Happened {
        key: format!("github:{repository}:{key}"),
        at,
        title: format!("{words}: {repository} #{number} {title}"),
        who,
        about: json!({ "repository": repository, "labels": labels(pull), "url": pull["html_url"] }),
        output,
        chat: None,
    }
}

pub(super) async fn look(
    inner: &Inner,
    trigger: &Trigger,
    account: &Value,
) -> Result<Seen, Trouble> {
    let repositories = trigger.lines("repository");
    check(&repositories).map_err(Trouble::Failed)?;
    let asking = Asking {
        inner,
        account: &trigger.account,
        token: account["apiKey"].as_str().unwrap_or_default().trim(),
    };
    let mut cursor = trigger.cursor.clone();
    let mut me = cursor["me"].as_str().unwrap_or_default().to_owned();
    if me.is_empty() {
        let answer = asking.get("/user", None).await?;
        set_clock(&mut cursor, answer.date);
        me = answer.body["login"].as_str().unwrap_or_default().to_owned();
        if me.is_empty() {
            return Err(Trouble::Failed(
                "GitHub didn't say whose key this is. Use a personal access token.".into(),
            ));
        }
        cursor["me"] = json!(me);
    }
    let mut events = Vec::new();
    for repository in &repositories {
        let mut place = cursor["repositories"][repository].clone();
        if !place.is_object() {
            place = json!({ "start": cursor["start"] });
        }
        let began = service_now(&cursor);
        look_in(&asking, trigger, &me, repository, &mut place, &mut events).await?;
        place["since"] = json!(began);
        cursor["repositories"][repository] = place;
    }
    // A repository that was taken out isn't remembered.
    if let Some(kept) = cursor["repositories"].as_object_mut() {
        kept.retain(|name, _| repositories.contains(name));
    }
    Ok(Seen { events, cursor })
}

async fn look_in(
    asking: &Asking<'_>,
    trigger: &Trigger,
    me: &str,
    repository: &str,
    place: &mut Value,
    events: &mut Vec<Happened>,
) -> Result<(), Trouble> {
    let from = since(place);
    let first = place["since"].is_null();
    let trial = trigger.cursor["trial"] == true;
    let list = |page: usize| {
        format!("/repos/{repository}/pulls?state=all&sort=updated&direction=desc&per_page={PAGE}&page={page}")
    };
    let answer = asking.get(&list(1), place["etag"].as_str()).await?;
    let mut pulls = match answer.status {
        304 => Vec::new(),
        200 => answer.body.as_array().cloned().unwrap_or_default(),
        _ => {
            return Err(Trouble::Failed(format!(
                "GitHub doesn't show {repository} to this key. Check the name and what the key may read."
            )))
        }
    };
    let changed = answer.status == 200;
    if changed {
        place["etag"] = json!(answer.etag);
        let open: Vec<Value> = pulls
            .iter()
            .filter(|pull| pull["state"] == "open" && wanted(trigger, pull))
            .take(MOST_OPEN)
            .map(slim)
            .collect();
        place["open"] = json!(open);
        let mut page = 1;
        while pulls.len() == page * PAGE
            && page < MOST_PAGES
            && !trial
            && pulls
                .last()
                .is_some_and(|pull| time_of(&pull["updated_at"]) >= from)
        {
            page += 1;
            let more = asking.read(&list(page)).await?.unwrap_or(Value::Null);
            pulls.extend(more.as_array().cloned().unwrap_or_default());
        }
    }
    if trigger.event() == "check_failed" {
        return look_at_checks(asking, trigger, me, repository, place, events).await;
    }
    if trial {
        pulls.truncate(10);
    }
    let mut heads: Map<String, Value> = place["heads"].as_object().cloned().unwrap_or_default();
    for pull in &pulls {
        let number = pull["number"].as_i64().unwrap_or(0);
        let commit = pull["head"]["sha"].as_str().unwrap_or_default();
        let known = heads.insert(number.to_string(), json!(commit));
        let created = time_of(&pull["created_at"]);
        if time_of(&pull["updated_at"]) < from || !wanted(trigger, pull) {
            continue;
        }
        match trigger.event() {
            "opened" if created >= from => {
                let author = who(pull["user"]["login"].as_str(), me);
                let output = told("opened", repository, pull);
                events.push(happened(
                    format!("pull:{number}:opened"),
                    created,
                    "Opened",
                    author,
                    repository,
                    pull,
                    output,
                ));
            }
            "merged" => {
                let at = time_of(&pull["merged_at"]);
                if at < from {
                    continue;
                }
                let whole = asking
                    .read(&format!("/repos/{repository}/pulls/{number}"))
                    .await?
                    .unwrap_or(Value::Null);
                let by = whole["merged_by"]["login"].as_str();
                let mut output = told("merged", repository, pull);
                output["mergedBy"] = json!(by);
                events.push(happened(
                    format!("pull:{number}:merged"),
                    at,
                    "Merged",
                    who(by, me),
                    repository,
                    pull,
                    output,
                ));
            }
            "updated" => {
                // A new pull request is opened, not updated, and one whose commit is the same only got a comment.
                if created >= from
                    || known.as_ref().is_some_and(|known| known == commit)
                    || (first && !trial)
                {
                    continue;
                }
                let home = pull["head"]["repo"]["full_name"]
                    .as_str()
                    .unwrap_or_default();
                let branch = pull["head"]["ref"].as_str().unwrap_or_default();
                let Some((by, at)) = asking.pushed(repository, home, branch, commit).await? else {
                    continue;
                };
                if at < from && known.is_none() {
                    continue;
                }
                let mut output = told("updated", repository, pull);
                output["pushedBy"] = json!(by);
                events.push(happened(
                    format!("pull:{number}:{commit}"),
                    at,
                    "Updated",
                    who(by.as_deref(), me),
                    repository,
                    pull,
                    output,
                ));
            }
            "review" => {
                for page in 1..=MOST_PAGES {
                    let reviews = asking
                        .read(&format!(
                            "/repos/{repository}/pulls/{number}/reviews?per_page=100&page={page}"
                        ))
                        .await?
                        .unwrap_or(Value::Null);
                    let reviews = reviews.as_array().cloned().unwrap_or_default();
                    for review in &reviews {
                        let at = time_of(&review["submitted_at"]);
                        if at < from || review["state"] == "PENDING" {
                            continue;
                        }
                        let by = review["user"]["login"].as_str();
                        let mut output = told("review", repository, pull);
                        output["review"] = json!({
                            "state": review["state"].as_str().unwrap_or_default().to_lowercase(),
                            "text": clip(review["body"].as_str().unwrap_or_default(), 20_000),
                            "author": by,
                            "url": review["html_url"],
                        });
                        events.push(happened(
                            format!("review:{}", review["id"]),
                            at,
                            "Reviewed",
                            who(by, me),
                            repository,
                            pull,
                            output,
                        ));
                    }
                    if reviews.len() < 100 {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    if changed {
        // Only the last ones are remembered. For an older one GitHub is asked when its commit came.
        let mut numbers: Vec<i64> = heads
            .keys()
            .filter_map(|number| number.parse().ok())
            .collect();
        numbers.sort_unstable_by(|a, b| b.cmp(a));
        for number in numbers.into_iter().skip(MOST_HEADS) {
            heads.remove(&number.to_string());
        }
        place["heads"] = Value::Object(heads);
    }
    Ok(())
}

/// What of a pull request its checks need, kept between two looks.
fn slim(pull: &Value) -> Value {
    json!({
        "number": pull["number"], "title": pull["title"], "html_url": pull["html_url"], "draft": pull["draft"],
        "body": clip(pull["body"].as_str().unwrap_or_default(), 2_000),
        "user": { "login": pull["user"]["login"] },
        "labels": labels(pull).into_iter().map(|name| json!({ "name": name })).collect::<Vec<_>>(),
        "head": { "ref": pull["head"]["ref"], "sha": pull["head"]["sha"], "repo": { "full_name": pull["head"]["repo"]["full_name"] } },
        "base": { "ref": pull["base"]["ref"] },
    })
}

/// How the checks of one commit stand, read from both kinds GitHub has.
#[derive(Default, Debug, PartialEq)]
struct Checks {
    pending: bool,
    failed: Vec<(String, String)>,
    last: i64,
}

fn checks_of(runs: &Value, statuses: &Value) -> Checks {
    let mut seen = Checks::default();
    for run in runs["check_runs"].as_array().into_iter().flatten() {
        if run["status"] != "completed" {
            seen.pending = true;
            continue;
        }
        if matches!(
            run["conclusion"].as_str(),
            Some("failure" | "timed_out" | "startup_failure")
        ) {
            seen.failed.push((
                run["name"].as_str().unwrap_or_default().to_owned(),
                run["html_url"].as_str().unwrap_or_default().to_owned(),
            ));
        }
        seen.last = seen.last.max(time_of(&run["completed_at"]));
    }
    for status in statuses["statuses"].as_array().into_iter().flatten() {
        match status["state"].as_str() {
            Some("pending") => {
                seen.pending = true;
                continue;
            }
            Some("failure" | "error") => seen.failed.push((
                status["context"].as_str().unwrap_or_default().to_owned(),
                status["target_url"].as_str().unwrap_or_default().to_owned(),
            )),
            _ => {}
        }
        seen.last = seen.last.max(time_of(&status["updated_at"]));
    }
    seen
}

/// Checks end without the pull request changing, so each open one is asked about. One commit counts once, when all
/// its checks are through and one failed.
async fn look_at_checks(
    asking: &Asking<'_>,
    trigger: &Trigger,
    me: &str,
    repository: &str,
    place: &mut Value,
    events: &mut Vec<Happened>,
) -> Result<(), Trouble> {
    let start = place["start"].as_i64().unwrap_or(i64::MAX);
    let mut commits = place["open"].as_array().cloned().unwrap_or_default();
    let base = trigger.text("base");
    // With a base branch chosen, the branch itself counts too. A label is something only pull requests have.
    if !base.is_empty() && trigger.text("label").is_empty() {
        let name: String = url::form_urlencoded::byte_serialize(base.as_bytes()).collect();
        if let Some(branch) = asking
            .read(&format!("/repos/{repository}/branches/{name}"))
            .await?
        {
            commits.push(json!({
                "title": base, "html_url": branch["_links"]["html"],
                "head": { "ref": base, "sha": branch["commit"]["sha"], "repo": { "full_name": repository } },
                "base": { "ref": base },
            }));
        }
    }
    let before = place["checks"].as_object().cloned().unwrap_or_default();
    let mut kept = Map::new();
    for pull in &commits {
        let Some(commit) = pull["head"]["sha"].as_str().filter(|sha| !sha.is_empty()) else {
            continue;
        };
        let mut state = before.get(commit).cloned().unwrap_or_else(|| json!({}));
        if state["over"] == true {
            kept.insert(commit.to_owned(), state);
            continue;
        }
        for (part, path) in [
            (
                "runs",
                format!("/repos/{repository}/commits/{commit}/check-runs?per_page=100"),
            ),
            (
                "statuses",
                format!("/repos/{repository}/commits/{commit}/status?per_page=100"),
            ),
        ] {
            let answer = asking.get(&path, state[part]["etag"].as_str()).await?;
            if answer.status == 200 {
                let seen = if part == "runs" {
                    checks_of(&answer.body, &Value::Null)
                } else {
                    checks_of(&Value::Null, &answer.body)
                };
                state[part] = json!({
                    "etag": answer.etag, "pending": seen.pending, "failed": seen.failed, "last": seen.last,
                });
            } else if answer.status != 304 && part == "runs" {
                return Err(Trouble::Failed(format!(
                    "GitHub doesn't show the checks of {repository} to this key. Let it read checks."
                )));
            }
        }
        let pending = state["runs"]["pending"] == true || state["statuses"]["pending"] == true;
        let failed: Vec<Value> = ["runs", "statuses"]
            .iter()
            .flat_map(|part| {
                state[*part]["failed"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .map(|each| json!({ "name": each[0], "url": each[1] }))
            .collect();
        let last = ["runs", "statuses"]
            .iter()
            .filter_map(|part| state[*part]["last"].as_i64())
            .max()
            .unwrap_or(0);
        if pending || failed.is_empty() {
            kept.insert(commit.to_owned(), state);
            continue;
        }
        if last >= start {
            let home = pull["head"]["repo"]["full_name"]
                .as_str()
                .unwrap_or_default();
            let branch = pull["head"]["ref"].as_str().unwrap_or_default();
            let by = asking
                .pushed(repository, home, branch, commit)
                .await?
                .and_then(|(by, _)| by);
            let names: Vec<&str> = failed
                .iter()
                .filter_map(|check| check["name"].as_str())
                .collect();
            let mut output = told("check_failed", repository, pull);
            output["pushedBy"] = json!(by);
            output["checkNames"] = json!(names.join(", "));
            output["checks"] = json!(failed);
            events.push(happened(
                format!("checks:{commit}"),
                last,
                "Check failed",
                who(by.as_deref(), me),
                repository,
                pull,
                output,
            ));
        }
        kept.insert(commit.to_owned(), json!({ "over": true }));
    }
    place["checks"] = Value::Object(kept);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_of_repositories_go_into_an_address() {
        assert!(check(&["owner/some.name-1".into()]).is_ok());
        for wrong in ["owner", "a/b/c", "a/..", "a/b?c=d", "a b/c", "/b"] {
            assert!(check(&[wrong.into()]).is_err(), "{wrong}");
        }
    }

    #[test]
    fn checks_count_once_all_are_through() {
        let runs = json!({ "check_runs": [
            { "name": "test", "status": "completed", "conclusion": "failure", "html_url": "u", "completed_at": "2026-01-01T00:00:10Z" },
            { "name": "lint", "status": "in_progress", "conclusion": null },
        ]});
        let seen = checks_of(&runs, &Value::Null);
        assert!(seen.pending);
        assert_eq!(seen.failed, [("test".to_owned(), "u".to_owned())]);
        let statuses =
            json!({ "statuses": [{ "state": "success", "updated_at": "2026-01-01T00:00:20Z" }] });
        let seen = checks_of(&Value::Null, &statuses);
        assert_eq!((seen.pending, seen.failed.len()), (false, 0));
        assert!(seen.last > 0);
    }
}
