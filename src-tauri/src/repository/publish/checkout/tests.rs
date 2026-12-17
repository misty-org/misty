// T3 SourceControlRepositoryService.test.ts, adapted to a local-only Git fixture.
use super::*;
use git2::{RepositoryInitOptions, Signature};
use std::path::PathBuf;
use tempfile::{tempdir, TempDir};

const NAME: &str = "published";
const BRANCH_NAME: &str = "feature/client";
const URL: &str = "https://github.com/reviewer/project.git";
const SSH: &str = "git@gitlab.com:reviewer/project.git";

fn checkout() -> (TempDir, PathBuf, Repository) {
    let temp = tempdir().unwrap();
    let dir = temp.path().canonicalize().unwrap().join("new checkout");
    let repo = Repository::init_opts(
        &dir,
        RepositoryInitOptions::new()
            .external_template(false)
            .initial_head(BRANCH_NAME),
    )
    .unwrap();
    (temp, dir, repo)
}

fn commit(repo: &Repository, data: &str) -> String {
    let author = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let mut builder = repo.treebuilder(None).unwrap();
    builder
        .insert("file", repo.blob(data.as_bytes()).unwrap(), 0o100644)
        .unwrap();
    let tree = repo.find_tree(builder.write().unwrap()).unwrap();
    let parent = repo.head().ok().map(|head| head.peel_to_commit().unwrap());
    let parents = parent.iter().collect::<Vec<_>>();
    repo.commit(Some("HEAD"), &author, &author, data, &tree, &parents)
        .unwrap()
        .to_string()
}

#[test]
fn unborn_branch_gets_one_remote_without_creating_a_commit() {
    let (_dir, root, repo) = checkout();
    assert_eq!(inspect(&root).unwrap(), (BRANCH_NAME.into(), None));
    attach(&root, BRANCH_NAME, None, NAME, SSH).unwrap();
    assert_eq!(repo.find_remote(NAME).unwrap().url(), Some(SSH));
    assert!(repo.head().is_err());
    assert!(inspect(&root).is_err());
    assert!(attach(&root, BRANCH_NAME, None, NAME, URL).is_err());
    assert_eq!(repo.find_remote(NAME).unwrap().url(), Some(SSH));
}

#[test]
fn refuses_nested_bare_detached_and_moved_reviews() {
    let (_dir, root, repo) = checkout();
    let head = commit(&repo, "reviewed");
    assert_eq!(
        inspect(&root).unwrap(),
        (BRANCH_NAME.into(), Some(head.clone()))
    );
    let nested = root.join("nested");
    fs::create_dir(&nested).unwrap();
    assert!(inspect(&nested).is_err());
    assert!(inspect(repo.path()).is_err());
    assert!(attach(&root, "trunk", Some(&head), NAME, URL).is_err());
    assert!(attach(&root, BRANCH_NAME, None, NAME, URL).is_err());
    let next = commit(&repo, "unreviewed");
    assert!(attach(&root, BRANCH_NAME, Some(&head), NAME, URL).is_err());
    repo.set_head_detached(Oid::from_str(&next).unwrap())
        .unwrap();
    assert!(inspect(&root).is_err());
    assert!(repo.remotes().unwrap().is_empty());
}

#[test]
fn rejects_push_only_config_rewrites_extra_urls_and_changed_tips() {
    let (_dir, root, repo) = checkout();
    let head = commit(&repo, "reviewed");
    let mut cfg = repo.config().unwrap();
    cfg.set_str("remote.published.pushurl", SSH).unwrap();
    assert!(inspect(&root).is_err());
    cfg.remove("remote.published.pushurl").unwrap();
    let rewrite = "url.https://other.invalid/.pushinsteadof";
    cfg.set_str(rewrite, "https://github.com/").unwrap();
    assert!(attach(&root, BRANCH_NAME, Some(&head), NAME, URL).is_err());
    assert!(repo.remotes().unwrap().is_empty());
    cfg.remove(rewrite).unwrap();
    attach(&root, BRANCH_NAME, Some(&head), NAME, URL).unwrap();
    assert!(reviewed(&root, BRANCH_NAME, &head, NAME, URL).is_ok());
    cfg.set_str("remote.published.pushurl", SSH).unwrap();
    assert!(reviewed(&root, BRANCH_NAME, &head, NAME, URL).is_err());
    cfg.remove("remote.published.pushurl").unwrap();
    commit(&repo, "after attach");
    assert!(reviewed(&root, BRANCH_NAME, &head, NAME, URL).is_err());
    cfg.set_multivar("remote.published.url", "^never$", SSH)
        .unwrap();
    assert!(check_remote(&repo, NAME, URL, true).is_err());
}

#[test]
fn pins_protocol_helper_and_a_single_non_forced_refspec() {
    for url in [
        "file:///tmp/repo.git",
        "https://github.com.evil.invalid/u/p.git",
        "https://gitlab.com/user/../project.git",
        "git@github.com:user/other/repo.git",
        "https://github.com/u/p.git?query",
        "https://user@github.com/u/p.git",
        "git@github.com:u/p.git\n",
        "git@github.com:-option/p.git",
    ] {
        assert!(destination(NAME, url).is_err());
    }
    assert!(destination("--all", URL).is_err());
    for (url, helper) in [
        (
            URL,
            Some("credential.https://github.com.helper=!gh auth git-credential"),
        ),
        (
            "https://gitlab.com/u/p.git",
            Some("credential.https://gitlab.com.helper=!glab auth git-credential"),
        ),
        (SSH, None),
        ("git@github.com:u/p.git", None),
    ] {
        let kind = destination(NAME, url).unwrap();
        let args = push_args(kind, BRANCH_NAME, "abc", url);
        assert_eq!(
            args.iter()
                .find(|a| a.contains("helper=!"))
                .map(String::as_str),
            helper
        );
        assert!(args.iter().any(|a| a == "http.followRedirects=false"));
        assert_eq!(
            &args[args.len() - 3..],
            ["--", url, "abc:refs/heads/feature/client"]
        );
        assert!(!args
            .iter()
            .any(|a| a.starts_with("--force") || a == "--tags" || a == "--all"));
    }
}

#[test]
fn isolated_publish_transfers_only_the_confirmed_branch_and_tracks_it() {
    let (temp, root, repo) = checkout();
    let head = commit(&repo, "reviewed");
    let id = Oid::from_str(&head).unwrap();
    let review = repo.find_commit(id).unwrap();
    repo.branch("not-published", &review, false).unwrap();
    repo.tag_lightweight("local-tag", review.as_object(), false)
        .unwrap();
    fs::write(root.join("file"), "uncommitted").unwrap();
    let mut cfg = repo.config().unwrap();
    cfg.set_str("core.sshCommand", "not-an-executable").unwrap();
    cfg.set_str("push.followTags", "true").unwrap();
    cfg.set_str("credential.helper", "not-a-helper").unwrap();
    attach(&root, BRANCH_NAME, Some(&head), NAME, SSH).unwrap();
    let checked = reviewed(&root, BRANCH_NAME, &head, NAME, SSH).unwrap();
    let git = Git::find().unwrap().isolated();
    let staged = stage(&git, &checked).unwrap();
    let isolated = Repository::open_bare(staged.path()).unwrap();
    assert!(isolated.remotes().unwrap().is_empty());
    assert!(isolated.references().unwrap().next().is_none());
    assert!(isolated
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap()
        .get_entry("core.sshCommand")
        .is_err());

    // Only the fixture replaces the literal destination. The parent checkout
    // never gains file transport, an executable hook or an actual network URL.
    let bare = Repository::init_bare(temp.path().join("local bare.git")).unwrap();
    let mut args = push_args(destination(NAME, SSH).unwrap(), BRANCH_NAME, &head, SSH);
    let dest = args.len() - 2;
    assert_eq!(args[dest], SSH);
    args[dest] = bare.path().to_str().unwrap().to_string();
    assert!(!args.iter().any(|arg| arg == SSH));
    git.in_dir(staged.path())
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .run()
        .unwrap();
    assert_eq!(
        bare.find_branch(BRANCH_NAME, BranchType::Local)
            .unwrap()
            .get()
            .target(),
        Some(id)
    );
    assert_eq!(bare.references().unwrap().count(), 1);
    assert_eq!(
        fs::read_to_string(root.join("file")).unwrap(),
        "uncommitted"
    );
    track(&root, BRANCH_NAME, &head, NAME, SSH).unwrap();
    let local = repo.find_branch(BRANCH_NAME, BranchType::Local).unwrap();
    let upstream = local.upstream().unwrap();
    assert_eq!(upstream.name().unwrap(), Some("published/feature/client"));
    assert_eq!(upstream.get().target(), Some(id));
}

#[test]
fn tracking_does_not_replace_a_preexisting_upstream() {
    let (_dir, root, repo) = checkout();
    let head = commit(&repo, "reviewed");
    attach(&root, BRANCH_NAME, Some(&head), NAME, URL).unwrap();
    let mut config = repo.config().unwrap();
    let key = "branch.feature/client.remote";
    config.set_str(key, ".").unwrap();
    assert!(track(&root, BRANCH_NAME, &head, NAME, URL).is_err());
    assert_eq!(config.get_string(key).unwrap(), ".");
    assert!(repo
        .find_reference("refs/remotes/published/feature/client")
        .is_err());
}

#[cfg(unix)]
#[test]
fn refuses_symlinked_git_metadata_and_alternate_object_stores() {
    let (dir, root, repo) = checkout();
    let alias = dir.path().join("alias");
    fs::create_dir(&alias).unwrap();
    std::os::unix::fs::symlink(repo.path(), alias.join(".git")).unwrap();
    assert!(inspect(&alias.canonicalize().unwrap()).is_err());
    fs::create_dir_all(repo.path().join("objects/info")).unwrap();
    fs::write(repo.path().join("objects/info/alternates"), "/other").unwrap();
    assert!(inspect(&root).is_err());

    let (dir, root, repo) = checkout();
    let store = repo.path().join("objects");
    let outside = dir.path().join("another object store");
    fs::rename(&store, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &store).unwrap();
    assert!(inspect(&root).is_err());
    assert!(attach(&root, BRANCH_NAME, None, NAME, URL).is_err());
    assert!(repo.remotes().unwrap().is_empty());
}
