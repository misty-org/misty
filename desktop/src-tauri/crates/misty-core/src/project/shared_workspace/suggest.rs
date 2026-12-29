//! What sharing a project would use: its remote, the branch to start from, and the steps that get it ready.

use std::path::Path;

use serde::Serialize;

use super::{SetupStep, BRANCH_START};
use crate::project::git::{Repo, LONG};
use crate::project::git_address::{checked_url, remote_key, repository_name};
use crate::project::git_remote::git_origin;
use crate::project::scrub;

const MOST_BRANCHES: usize = 100;
const LONGEST_SLUG: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub name: String,
    pub repo_url: String,
    pub base_branch: String,
    pub branches: Vec<String>,
    pub branch: String,
    pub setup: Vec<SetupStep>,
    pub can_push: bool,
    pub push_problem: Option<String>,
}

/// The lock files people keep, and the step each one means. The first that is there counts for its kind.
const STEPS: &[&[(&str, &[&str])]] = &[
    &[
        ("pnpm-lock.yaml", &["pnpm", "install", "--frozen-lockfile"]),
        ("bun.lock", &["bun", "install", "--frozen-lockfile"]),
        ("bun.lockb", &["bun", "install", "--frozen-lockfile"]),
        ("yarn.lock", &["yarn", "install"]),
        ("package-lock.json", &["npm", "ci"]),
    ],
    &[
        ("uv.lock", &["uv", "sync"]),
        ("poetry.lock", &["poetry", "install"]),
        ("Pipfile.lock", &["pipenv", "sync"]),
    ],
    &[("Gemfile.lock", &["bundle", "install"])],
    &[("composer.lock", &["composer", "install"])],
    &[("Cargo.lock", &["cargo", "fetch", "--locked"])],
    &[("go.sum", &["go", "mod", "download"])],
];

fn suggested_steps(root: &Path) -> Vec<SetupStep> {
    STEPS
        .iter()
        .filter_map(|kind| kind.iter().find(|(file, _)| root.join(file).is_file()))
        .map(|(_, argv)| SetupStep {
            argv: argv.iter().map(|word| (*word).to_owned()).collect(),
        })
        .collect()
}

pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= LONGEST_SLUG {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "work".into()
    } else {
        slug.to_owned()
    }
}

pub fn suggest(folder: &Path) -> Result<Suggestion, String> {
    let repo = Repo::read(folder).map_err(|why| format!("not_git: {why}"))?;
    if repo.head().is_none() {
        return Err("not_git: Make a first commit in this project, then share it.".into());
    }
    let origin = git_origin(folder).map_err(|_| no_remote())?;
    let url = scrub::address(origin.url.trim());
    if url.is_empty() {
        return Err(no_remote());
    }
    let url = checked_url(&url).map_err(|_| {
        "no_remote: This project\u{2019}s remote is a folder on this computer. Everyone in a shared workspace needs one \
they can all reach, such as on GitHub."
            .to_owned()
    })?;
    Ok(about(&repo, url, origin.default_branch))
}

fn no_remote() -> String {
    "no_remote: This project has no Git remote. Push it to a place everyone can reach, such as GitHub, then share it."
        .into()
}

fn about(repo: &Repo, url: String, base_branch: String) -> Suggestion {
    let name = repository_name(&url).unwrap_or_else(|| "project".into());
    let branches: Vec<String> = repo
        .run()
        .args([
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)",
            "refs/remotes/origin",
        ])
        .run()
        .map(|out| {
            out.lines()
                .iter()
                .filter_map(|name| name.strip_prefix("refs/remotes/origin/"))
                .filter(|name| {
                    *name != "HEAD" && *name != base_branch && !name.starts_with(BRANCH_START)
                })
                .take(MOST_BRANCHES)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let mut suggestion = Suggestion {
        branch: format!("{BRANCH_START}{}", slug(&name)),
        name,
        base_branch,
        branches,
        setup: suggested_steps(&repo.top),
        ..Suggestion::default()
    };
    match taken(repo) {
        Ok(taken) => {
            suggestion.branch = free(&suggestion.branch, &taken);
            suggestion.push_problem = push_problem(repo, &suggestion.branch, &url);
        }
        Err(why) => suggestion.push_problem = Some(why),
    }
    suggestion.can_push = suggestion.push_problem.is_none();
    suggestion.repo_url = url;
    suggestion
}

fn taken(repo: &Repo) -> Result<Vec<String>, String> {
    let pattern = format!("refs/heads/{BRANCH_START}*");
    repo.run()
        .person_remote()
        .args(["ls-remote", "--heads", "origin", &pattern])
        .run()
        .map(|out| {
            out.lines()
                .iter()
                .filter_map(|line| line.split_once('\t'))
                .filter_map(|(_, name)| name.strip_prefix("refs/heads/"))
                .map(str::to_owned)
                .collect()
        })
        .map_err(|failure| scrub::words(&failure.plain(Some("the project\u{2019}s remote"))))
}

fn free(wanted: &str, taken: &[String]) -> String {
    let is_free = |name: &str| !taken.iter().any(|known| known.eq_ignore_ascii_case(name));
    if is_free(wanted) {
        return wanted.to_owned();
    }
    (2..)
        .map(|number| format!("{wanted}-{number}"))
        .find(|name| is_free(name))
        .unwrap_or_else(|| wanted.to_owned())
}

/// Tries the push the workspace would start with, and sends nothing.
fn push_problem(repo: &Repo, branch: &str, url: &str) -> Option<String> {
    let place = remote_key(url).unwrap_or_else(|| "the repository".into());
    repo.run()
        .person_remote()
        .timeout(LONG)
        .args([
            "push",
            "--dry-run",
            "--no-verify",
            "--no-follow-tags",
            "--recurse-submodules=no",
            "origin",
            &format!("HEAD:refs/heads/{branch}"),
        ])
        .run()
        .err()
        .map(|failure| scrub::words(&failure.push_error(&place)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::shared_workspace::test_team::{git, Team};
    use crate::project::test_repo::TestRepo;

    #[test]
    fn a_project_without_a_shared_remote_says_what_to_do() {
        let folder = tempfile::tempdir().unwrap();
        assert!(suggest(folder.path()).unwrap_err().starts_with("not_git: "));
        let repo = TestRepo::new();
        assert!(suggest(repo.path()).unwrap_err().starts_with("no_remote: "));
        repo.git(&["remote", "add", "origin", "/somewhere/app.git"]);
        assert!(suggest(repo.path()).unwrap_err().starts_with("no_remote: "));
    }

    #[test]
    fn suggests_a_free_branch_and_the_steps_the_project_needs() {
        let team = Team::new();
        let ana = team.person("ana");
        git(
            &ana.root,
            &["push", "-q", "origin", "HEAD:refs/heads/feature"],
        );
        git(&ana.root, &["fetch", "-q"]);
        ana.write("pnpm-lock.yaml", "");
        ana.write("package-lock.json", "");
        ana.write("Cargo.lock", "");
        let repo = Repo::read(&ana.root).unwrap();
        // The name comes from the address, and this workspace's own branch is taken already.
        let found = about(
            &repo,
            "https://github.com/team/app.git".into(),
            "main".into(),
        );
        assert_eq!(found.branch, "misty/shared/app-2");
        assert_eq!(found.branches, ["feature"]);
        assert_eq!(
            (found.name.as_str(), found.base_branch.as_str()),
            ("app", "main")
        );
        assert!(found.can_push, "{:?}", found.push_problem);
        let steps: Vec<_> = found.setup.iter().map(|step| step.argv.join(" ")).collect();
        assert_eq!(
            steps,
            ["pnpm install --frozen-lockfile", "cargo fetch --locked"]
        );
        assert!(!team.remote_git(&["branch", "--list"]).contains("app-2"));
    }

    #[test]
    fn slugs_are_short_and_plain() {
        assert_eq!(slug("My App (v2)"), "my-app-v2");
        assert_eq!(slug("\u{65e5}\u{672c}"), "work");
        assert!(slug(&"a-".repeat(100)).len() <= LONGEST_SLUG);
    }
}
