//! What Misty reads and does on GitHub to look after one pull request with no window open. It uses the GitHub CLI and the
//! sign-in it has on this computer, names the repository itself instead of letting the CLI guess it from a folder, and
//! ties every change to the commit that was read.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::detect_forge_url;
use super::tracker::checks::logs::excerpt;
use super::tracker::{neutral_dir, provider_output};
use crate::project::git::Repo;
use crate::project::git_address::{checked_branch, checked_commit, remote_key};
use crate::project::scrub;

const ONLY_GITHUB: &str = "Misty can look after pull requests on GitHub only, for now.";
const UNREADABLE: &str =
    "GitHub couldn't be read. Check the GitHub CLI's sign-in and its access to this repository.";
const CHANGED: &str = "The pull request changed while it was read.";
/// More pages than this of checks or threads, and the pull request counts as not fully read.
const MOST_PAGES: usize = 10;

const PULL: &str = r#"query($owner: String!, $repo: String!, $pr: Int!) {
  viewer { login }
  repository(owner: $owner, name: $repo) {
    viewerPermission viewerDefaultMergeMethod
    mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed
    defaultBranchRef { name }
    pullRequest(number: $pr) {
      id number url title state isDraft isCrossRepository
      headRefName headRefOid baseRefName author { login }
      mergeable mergeStateStatus reviewDecision
      isInMergeQueue isMergeQueueEnabled
      timelineItems(last: 1, itemTypes: [REMOVED_FROM_MERGE_QUEUE_EVENT]) {
        nodes { ... on RemovedFromMergeQueueEvent { id reason } }
      }
      commits(last: 1) { nodes { commit { oid statusCheckRollup { contexts(first: 100) {
        pageInfo { hasNextPage endCursor }
        nodes {
          __typename
          ... on CheckRun { databaseId name status conclusion detailsUrl isRequired(pullRequestNumber: $pr) checkSuite { app { slug } } }
          ... on StatusContext { context state targetUrl isRequired(pullRequestNumber: $pr) }
        }
      } } } } }
      reviewThreads(first: 100) {
        pageInfo { hasNextPage endCursor }
        nodes { id isResolved path line originalLine
          comments(first: 50) { nodes { body url author { __typename login } } } }
      }
      reviews(last: 100) { nodes { id body state submittedAt author { __typename login } } }
    }
  }
}"#;

const MORE_CHECKS: &str = r#"query($owner: String!, $repo: String!, $pr: Int!, $after: String!) {
  repository(owner: $owner, name: $repo) { pullRequest(number: $pr) {
    headRefOid
    commits(last: 1) { nodes { commit { oid statusCheckRollup { contexts(first: 100, after: $after) {
      pageInfo { hasNextPage endCursor }
      nodes {
        __typename
        ... on CheckRun { databaseId name status conclusion detailsUrl isRequired(pullRequestNumber: $pr) checkSuite { app { slug } } }
        ... on StatusContext { context state targetUrl isRequired(pullRequestNumber: $pr) }
      }
    } } } } }
  } }
}"#;

const MORE_THREADS: &str = r#"query($owner: String!, $repo: String!, $pr: Int!, $after: String!) {
  repository(owner: $owner, name: $repo) { pullRequest(number: $pr) {
    headRefOid
    reviewThreads(first: 100, after: $after) {
      pageInfo { hasNextPage endCursor }
      nodes { id isResolved path line originalLine
        comments(first: 50) { nodes { body url author { __typename login } } } }
    }
  } }
}"#;

const FOR_BRANCH: &str = r#"query($owner: String!, $repo: String!, $branch: String!) {
  repository(owner: $owner, name: $repo) {
    pullRequests(headRefName: $branch, states: [OPEN], first: 20, orderBy: {field: CREATED_AT, direction: DESC}) {
      nodes { number isCrossRepository }
    }
  }
}"#;

const OPEN: &str = r#"query($owner: String!, $repo: String!) {
  repository(owner: $owner, name: $repo) {
    pullRequests(states: [OPEN], first: 100, orderBy: {field: UPDATED_AT, direction: DESC}) {
      nodes { number title headRefName isCrossRepository author { login } }
    }
  }
}"#;

const RESOLVE: &str = r#"mutation($thread: ID!) {
  resolveReviewThread(input: { threadId: $thread }) { thread { isResolved } }
}"#;

const ENQUEUE: &str = r#"mutation($pull: ID!, $head: GitObjectID!) {
  enqueuePullRequest(input: { pullRequestId: $pull, expectedHeadOid: $head }) { mergeQueueEntry { id } }
}"#;

/// The repository a pull request is in. It comes from the checkout's own `origin`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    host: String,
    owner: String,
    name: String,
}

impl Repository {
    pub fn of(folder: &Path) -> Result<Self, String> {
        let url = Repo::read(folder)?
            .ask(["remote", "get-url", "origin"])
            .ok_or("This folder's repository has no origin yet.")?;
        if detect_forge_url(&url) != "github" {
            return Err(ONLY_GITHUB.into());
        }
        Self::from_key(&remote_key(&url).ok_or(ONLY_GITHUB)?)
    }

    pub fn from_key(key: &str) -> Result<Self, String> {
        let fine = |part: &str| {
            !part.is_empty()
                && !part.starts_with(['.', '-'])
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        };
        // A repository's own name may start with a dot, such as `.github`.
        let named = |part: &str| {
            !matches!(part, "." | "..") && fine(part.strip_prefix('.').unwrap_or(part))
        };
        match key.split('/').collect::<Vec<_>>()[..] {
            [host, owner, name] if fine(host) && fine(owner) && named(name) => Ok(Self {
                host: host.to_ascii_lowercase(),
                owner: owner.into(),
                name: name.into(),
            }),
            _ => Err(ONLY_GITHUB.into()),
        }
    }

    /// `github.com/owner/name`.
    pub fn key(&self) -> String {
        format!("{}/{}/{}", self.host, self.owner, self.name)
    }

    pub fn same_as(&self, key: &str) -> bool {
        self.key().eq_ignore_ascii_case(key)
    }

    async fn graphql(
        &self,
        query: &str,
        number: Option<u64>,
        texts: &[(&str, &str)],
    ) -> Result<Value, String> {
        let mut args = vec![
            "api".to_owned(),
            "graphql".into(),
            "--hostname".into(),
            self.host.clone(),
            "-f".into(),
            format!("query={query}"),
        ];
        if let Some(number) = number {
            args.extend(["-F".into(), format!("pr={number}")]);
        }
        for (name, value) in texts {
            args.extend(["-f".into(), format!("{name}={value}")]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = provider_output("gh", &args, &neutral_dir()?, None).await?;
        // GitHub answers with what it could read beside what went wrong, and the CLI then fails with that answer in its
        // output. What is missing is told apart where it is read.
        serde_json::from_slice(&output.stdout).map_err(|_| UNREADABLE.to_owned())
    }

    async fn ask(
        &self,
        query: &str,
        number: Option<u64>,
        more: &[(&str, &str)],
    ) -> Result<Value, String> {
        let mut texts = vec![("owner", self.owner.as_str()), ("repo", self.name.as_str())];
        texts.extend_from_slice(more);
        self.graphql(query, number, &texts).await
    }
}

/// What GitHub said went wrong, without a sign-in in it.
fn complaint(answer: &Value) -> Option<String> {
    let said = answer["errors"][0]["message"].as_str()?.trim();
    (!said.is_empty()).then(|| scrub::words(said).chars().take(300).collect())
}

fn words(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullState {
    Open,
    Draft,
    Merged,
    Closed,
}

/// Checks that couldn't be read are `Unreadable`, which never counts as passing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecksState {
    Passing,
    Failing,
    Pending,
    Unreadable,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Failed,
    Pending,
    Neutral,
}

/// The same reading of a result as `classifyCheckOutcome` in `@misty-ui/desktop`, so a pull request looks alike everywhere.
fn outcome(raw: &str) -> Outcome {
    match raw.to_ascii_uppercase().as_str() {
        "SUCCESS" | "SKIPPED" => Outcome::Passed,
        "FAILURE" | "ERROR" | "STARTUP_FAILURE" | "TIMED_OUT" | "CANCELLED" | "STALE" => {
            Outcome::Failed
        }
        "NEUTRAL" => Outcome::Neutral,
        _ => Outcome::Pending,
    }
}

#[derive(Clone, Debug)]
pub struct Check {
    pub name: String,
    pub outcome: Outcome,
    pub required: bool,
    pub url: String,
    /// Set for a job of GitHub Actions, whose log can be read.
    pub job: Option<u64>,
}

/// A person or an app. An app's name can't be borrowed: GitHub itself says which of the two it is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Author {
    pub login: String,
    pub app: bool,
}

fn author(value: &Value) -> Author {
    Author {
        login: words(&value["login"]),
        app: value["__typename"] == "Bot",
    }
}

#[derive(Clone, Debug)]
pub struct Comment {
    pub author: Author,
    pub body: String,
}

#[derive(Clone, Debug)]
pub struct Thread {
    pub id: String,
    pub path: String,
    pub line: Option<u64>,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug)]
pub struct Review {
    pub id: String,
    pub author: Author,
    pub body: String,
    pub at: String,
}

#[derive(Clone, Debug)]
pub struct Pull {
    pub id: String,
    pub number: u64,
    pub url: String,
    pub title: String,
    pub author: String,
    pub state: PullState,
    /// The branch is in someone's fork, where Misty never pushes.
    pub from_fork: bool,
    pub head: String,
    pub head_sha: String,
    pub base: String,
    pub default_branch: String,
    /// `None` while GitHub still works it out.
    pub conflicts: Option<bool>,
    pub merge_state: String,
    pub decision: String,
    pub checks: Vec<Check>,
    pub checks_state: ChecksState,
    /// Unresolved ones only.
    pub threads: Vec<Thread>,
    pub reviews: Vec<Review>,
    pub has_queue: bool,
    pub in_queue: bool,
    /// The last time it was taken out of the merge queue, and why.
    pub left_queue: Option<(String, String)>,
    /// `merge`, `squash` and `rebase`, as far as the repository allows them.
    pub methods: Vec<String>,
    pub method: String,
    pub may_push: bool,
    /// The owner's own name on GitHub.
    pub viewer: String,
}

struct Page<'a> {
    nodes: &'a [Value],
    next: Option<String>,
}

fn page(list: &Value) -> Result<Page<'_>, String> {
    let nodes = list["nodes"].as_array().ok_or(UNREADABLE)?;
    let next = if list["pageInfo"]["hasNextPage"] == true {
        let cursor = list["pageInfo"]["endCursor"]
            .as_str()
            .filter(|c| !c.is_empty());
        Some(cursor.ok_or(UNREADABLE)?.to_owned())
    } else {
        None
    };
    Ok(Page { nodes, next })
}

fn check(node: &Value) -> Option<Check> {
    let required = node["isRequired"] == true;
    match node["__typename"].as_str()? {
        "CheckRun" => {
            let done = node["status"] == "COMPLETED";
            Some(Check {
                name: words(&node["name"]),
                outcome: if done {
                    outcome(node["conclusion"].as_str()?)
                } else {
                    Outcome::Pending
                },
                required,
                url: words(&node["detailsUrl"]),
                job: (node["checkSuite"]["app"]["slug"] == "github-actions")
                    .then(|| node["databaseId"].as_u64())
                    .flatten(),
            })
        }
        "StatusContext" => Some(Check {
            name: words(&node["context"]),
            outcome: outcome(node["state"].as_str()?),
            required,
            url: words(&node["targetUrl"]),
            job: None,
        }),
        _ => None,
    }
}

fn thread(node: &Value) -> Result<Option<Thread>, String> {
    if node["isResolved"] == true {
        return Ok(None);
    }
    let comments = node["comments"]["nodes"].as_array().ok_or(UNREADABLE)?;
    Ok(Some(Thread {
        id: node["id"].as_str().ok_or(UNREADABLE)?.to_owned(),
        path: words(&node["path"]),
        line: node["line"]
            .as_u64()
            .or_else(|| node["originalLine"].as_u64()),
        comments: comments
            .iter()
            .map(|comment| Comment {
                author: author(&comment["author"]),
                body: words(&comment["body"]),
            })
            .collect(),
    }))
}

fn state_of(checks: &[Check]) -> ChecksState {
    let any = |wanted| checks.iter().any(|check| check.outcome == wanted);
    if checks.is_empty() {
        ChecksState::None
    } else if any(Outcome::Failed) {
        ChecksState::Failing
    } else if any(Outcome::Pending) {
        ChecksState::Pending
    } else {
        ChecksState::Passing
    }
}

impl Pull {
    pub fn is_open(&self) -> bool {
        matches!(self.state, PullState::Open | PullState::Draft)
    }

    pub fn failing(&self) -> impl Iterator<Item = &Check> {
        self.checks
            .iter()
            .filter(|check| check.outcome == Outcome::Failed)
    }

    pub fn checks_running(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.outcome == Outcome::Pending)
    }

    /// Whether the checks let it merge: the required ones when the repository names any, and else all of them.
    pub fn checks_let_it_merge(&self) -> bool {
        if self.checks_state == ChecksState::Unreadable {
            return false;
        }
        let mut required = self.checks.iter().filter(|check| check.required).peekable();
        let passed = |check: &Check| matches!(check.outcome, Outcome::Passed | Outcome::Neutral);
        if required.peek().is_some() {
            required.all(passed)
        } else {
            self.checks.iter().all(passed)
        }
    }
}

/// Reads a pull request, with all of its checks and open threads on the newest commit.
pub async fn read(repository: &Repository, number: u64) -> Result<Pull, String> {
    let answer = repository.ask(PULL, Some(number), &[]).await?;
    let home = &answer["data"]["repository"];
    let raw = &home["pullRequest"];
    if raw.is_null() {
        return Err(complaint(&answer).unwrap_or_else(|| UNREADABLE.into()));
    }
    let head_sha = checked_commit(raw["headRefOid"].as_str().ok_or(UNREADABLE)?)?.to_owned();
    let (checks, checks_state) = checks_of(repository, number, raw, &head_sha, &answer).await?;
    let mut threads = Vec::new();
    let mut held = None;
    for _ in 0..MOST_PAGES {
        let listed = page(
            held.as_ref()
                .unwrap_or(raw)
                .get("reviewThreads")
                .ok_or(UNREADABLE)?,
        )?;
        for node in listed.nodes {
            threads.extend(thread(node)?);
        }
        let Some(after) = listed.next else {
            held = None;
            break;
        };
        let mut more = repository
            .ask(MORE_THREADS, Some(number), &[("after", &after)])
            .await?;
        if !more["errors"].is_null() {
            return Err(UNREADABLE.into());
        }
        let next = more["data"]["repository"]["pullRequest"].take();
        if next["headRefOid"] != head_sha {
            return Err(CHANGED.into());
        }
        held = Some(next);
    }
    if held.is_some() {
        return Err("This pull request has too many review threads to look after.".into());
    }
    let mut methods = Vec::new();
    for (name, allowed) in [
        ("squash", "squashMergeAllowed"),
        ("merge", "mergeCommitAllowed"),
        ("rebase", "rebaseMergeAllowed"),
    ] {
        if home[allowed] == true {
            methods.push(name.to_owned());
        }
    }
    let usual = words(&home["viewerDefaultMergeMethod"]).to_ascii_lowercase();
    let method = if methods.contains(&usual) {
        usual
    } else {
        methods.first().cloned().unwrap_or_default()
    };
    let left = &raw["timelineItems"]["nodes"][0];
    Ok(Pull {
        id: raw["id"].as_str().ok_or(UNREADABLE)?.to_owned(),
        number,
        url: words(&raw["url"]),
        title: words(&raw["title"]),
        author: words(&raw["author"]["login"]),
        state: match raw["state"].as_str() {
            Some("MERGED") => PullState::Merged,
            Some("CLOSED") => PullState::Closed,
            Some("OPEN") if raw["isDraft"] == true => PullState::Draft,
            Some("OPEN") => PullState::Open,
            _ => return Err(UNREADABLE.into()),
        },
        from_fork: raw["isCrossRepository"] != false,
        head: checked_branch(raw["headRefName"].as_str().ok_or(UNREADABLE)?)?.to_owned(),
        head_sha,
        base: checked_branch(raw["baseRefName"].as_str().ok_or(UNREADABLE)?)?.to_owned(),
        default_branch: words(&home["defaultBranchRef"]["name"]),
        conflicts: match raw["mergeable"].as_str() {
            Some("CONFLICTING") => Some(true),
            Some("MERGEABLE") => Some(false),
            _ => None,
        },
        merge_state: words(&raw["mergeStateStatus"]),
        decision: words(&raw["reviewDecision"]),
        checks,
        checks_state,
        threads,
        reviews: raw["reviews"]["nodes"]
            .as_array()
            .ok_or(UNREADABLE)?
            .iter()
            .map(|review| Review {
                id: words(&review["id"]),
                author: author(&review["author"]),
                body: words(&review["body"]),
                at: words(&review["submittedAt"]),
            })
            .collect(),
        has_queue: raw["isMergeQueueEnabled"] == true,
        in_queue: raw["isInMergeQueue"] == true,
        left_queue: left["id"]
            .as_str()
            .map(|id| (id.to_owned(), words(&left["reason"]))),
        methods,
        method,
        may_push: matches!(
            home["viewerPermission"].as_str(),
            Some("ADMIN" | "MAINTAIN" | "WRITE")
        ),
        viewer: words(&answer["data"]["viewer"]["login"]),
    })
}

/// All checks of the newest commit. A sign-in that may not see them, or a result this version doesn't know, makes them
/// unreadable.
async fn checks_of(
    repository: &Repository,
    number: u64,
    raw: &Value,
    head_sha: &str,
    answer: &Value,
) -> Result<(Vec<Check>, ChecksState), String> {
    let commit = &raw["commits"]["nodes"][0]["commit"];
    if commit["oid"] != head_sha {
        return Err(CHANGED.into());
    }
    let hidden = answer["errors"].as_array().is_some_and(|errors| {
        errors.iter().any(|error| {
            error["path"].as_array().is_none_or(|path| {
                path.iter()
                    .any(|step| step == "commits" || step == "statusCheckRollup")
            })
        })
    });
    if hidden {
        return Ok((Vec::new(), ChecksState::Unreadable));
    }
    if commit["statusCheckRollup"].is_null() {
        return Ok((Vec::new(), ChecksState::None));
    }
    let mut found = Vec::new();
    let mut held: Option<Value> = None;
    for _ in 0..MOST_PAGES {
        let contexts = match &held {
            Some(more) => &more["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"],
            None => &commit["statusCheckRollup"]["contexts"],
        };
        let Ok(listed) = page(contexts) else {
            return Ok((found, ChecksState::Unreadable));
        };
        for node in listed.nodes {
            match check(node) {
                Some(check) => found.push(check),
                None => return Ok((found, ChecksState::Unreadable)),
            }
        }
        let Some(after) = listed.next else {
            let state = state_of(&found);
            return Ok((found, state));
        };
        let mut more = repository
            .ask(MORE_CHECKS, Some(number), &[("after", &after)])
            .await?;
        if !more["errors"].is_null() {
            return Ok((found, ChecksState::Unreadable));
        }
        let next = more["data"]["repository"]["pullRequest"].take();
        if next["headRefOid"] != head_sha {
            return Err(CHANGED.into());
        }
        held = Some(next);
    }
    Ok((found, ChecksState::Unreadable))
}

/// The open pull request of a branch in this repository, if there is one.
pub async fn for_branch(repository: &Repository, branch: &str) -> Result<Option<u64>, String> {
    let branch = checked_branch(branch)?;
    let answer = repository
        .ask(FOR_BRANCH, None, &[("branch", branch)])
        .await?;
    let nodes = answer["data"]["repository"]["pullRequests"]["nodes"]
        .as_array()
        .ok_or_else(|| complaint(&answer).unwrap_or_else(|| UNREADABLE.into()))?;
    Ok(nodes
        .iter()
        .find(|node| node["isCrossRepository"] == false)
        .and_then(|node| node["number"].as_u64()))
}

#[derive(Clone, Debug, Serialize)]
pub struct OpenPull {
    pub number: u64,
    pub title: String,
    pub head: String,
    pub author: String,
}

/// The open pull requests whose branch is in this repository, the latest changed first.
pub async fn open_pulls(repository: &Repository) -> Result<Vec<OpenPull>, String> {
    let answer = repository.ask(OPEN, None, &[]).await?;
    let nodes = answer["data"]["repository"]["pullRequests"]["nodes"]
        .as_array()
        .ok_or_else(|| complaint(&answer).unwrap_or_else(|| UNREADABLE.into()))?;
    Ok(nodes
        .iter()
        .filter(|node| node["isCrossRepository"] == false)
        .filter_map(|node| {
            Some(OpenPull {
                number: node["number"].as_u64()?,
                title: words(&node["title"]),
                head: words(&node["headRefName"]),
                author: words(&node["author"]["login"]),
            })
        })
        .collect())
}

/// Whether these people may write to the repository. Someone GitHub gives no answer about may not.
pub async fn writers(repository: &Repository, logins: &[String]) -> HashMap<String, bool> {
    let mut found = HashMap::new();
    for login in logins {
        found.insert(login.clone(), may_write(repository, login).await);
    }
    found
}

async fn may_write(repository: &Repository, login: &str) -> bool {
    let fine = !login.is_empty()
        && login.len() <= 80
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    let Some(dir) = neutral_dir().ok().filter(|_| fine) else {
        return false;
    };
    let path = format!(
        "repos/{}/{}/collaborators/{login}/permission",
        repository.owner, repository.name
    );
    let args = ["api", "--hostname", &repository.host, &path];
    let Ok(output) = provider_output("gh", &args, &dir, None).await else {
        return false;
    };
    output.status.success()
        && serde_json::from_slice::<Value>(&output.stdout).is_ok_and(|answer| {
            matches!(
                answer["permission"].as_str(),
                Some("admin" | "write" | "maintain")
            )
        })
}

/// The end of a failed job's log and the errors in it, without anything that looks like a secret.
pub async fn failed_log(repository: &Repository, job: u64) -> Option<String> {
    let path = format!(
        "repos/{}/{}/actions/jobs/{job}/logs",
        repository.owner, repository.name
    );
    let args = ["api", "--hostname", &repository.host, &path];
    let output = provider_output("gh", &args, &neutral_dir().ok()?, None)
        .await
        .ok()
        .filter(|output| output.status.success())?;
    excerpt(&String::from_utf8_lossy(&output.stdout)).map(|found| found.text)
}

pub async fn resolve_thread(repository: &Repository, thread: &str) -> Result<(), String> {
    let answer = repository
        .graphql(RESOLVE, None, &[("thread", thread)])
        .await?;
    if answer["data"]["resolveReviewThread"]["thread"]["isResolved"] == true {
        Ok(())
    } else {
        Err(complaint(&answer).unwrap_or_else(|| "GitHub didn't resolve the comment.".into()))
    }
}

/// Merges the commit that was read and no other. GitHub refuses when the branch has a newer one.
pub async fn merge(repository: &Repository, pull: &Pull, method: &str) -> Result<(), String> {
    if !pull.methods.iter().any(|allowed| allowed == method) {
        return Err("This repository doesn't allow that way of merging.".into());
    }
    // The method is one of three known words here, so it can stand in the query.
    let query = format!(
        "mutation($pull: ID!, $head: GitObjectID!) {{ mergePullRequest(input: {{ pullRequestId: $pull, \
         expectedHeadOid: $head, mergeMethod: {} }}) {{ pullRequest {{ merged }} }} }}",
        match method {
            "merge" => "MERGE",
            "rebase" => "REBASE",
            _ => "SQUASH",
        }
    );
    let answer = repository
        .graphql(
            &query,
            None,
            &[("pull", &pull.id), ("head", &pull.head_sha)],
        )
        .await?;
    if answer["data"]["mergePullRequest"]["pullRequest"]["merged"] == true {
        Ok(())
    } else {
        Err(complaint(&answer).unwrap_or_else(|| "GitHub didn't merge it.".into()))
    }
}

pub async fn enqueue(repository: &Repository, pull: &Pull) -> Result<(), String> {
    let answer = repository
        .graphql(
            ENQUEUE,
            None,
            &[("pull", &pull.id), ("head", &pull.head_sha)],
        )
        .await?;
    if answer["data"]["enqueuePullRequest"]["mergeQueueEntry"]["id"].is_string() {
        Ok(())
    } else {
        Err(complaint(&answer).unwrap_or_else(|| "GitHub didn't put it in the merge queue.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(outcome: Outcome, required: bool) -> Check {
        Check {
            name: "test".into(),
            outcome,
            required,
            url: String::new(),
            job: None,
        }
    }

    #[test]
    fn a_repository_is_named_from_its_address_only() {
        let found = Repository::from_key("GitHub.com/owner/.github").unwrap();
        assert_eq!(found.key(), "github.com/owner/.github");
        for bad in [
            "github.com/owner",
            "github.com/a/b/c",
            "github.com/-a/b",
            "github.com/a/..",
        ] {
            assert!(Repository::from_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_results_are_never_green() {
        assert_eq!(outcome("SUCCESS"), Outcome::Passed);
        assert_eq!(outcome("ACTION_REQUIRED"), Outcome::Pending);
        assert_eq!(outcome("SOMETHING_NEW"), Outcome::Pending);
        let odd = json!({"__typename": "CheckRun", "status": "COMPLETED", "conclusion": null});
        assert!(check(&odd).is_none());
        assert_eq!(state_of(&[]), ChecksState::None);
        assert_eq!(
            state_of(&[run(Outcome::Failed, false), run(Outcome::Pending, false)]),
            ChecksState::Failing
        );
    }
}
