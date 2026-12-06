use super::*;

fn repo_with_origin(
    root: &std::path::Path,
    name: &str,
    origin: Option<&str>,
) -> std::path::PathBuf {
    let path = root.join(name);
    let repo = git2::Repository::init(&path).unwrap();
    if let Some(origin) = origin {
        repo.remote("origin", origin).unwrap();
    }
    path
}

#[test]
fn a_folder_s_owner_is_the_github_account_its_origin_belongs_to() {
    let root = tempfile::Builder::new()
        .prefix("misty-owners-")
        .tempdir()
        .unwrap();
    let ssh = repo_with_origin(root.path(), "ssh", Some("git@github.com:ada/engine.git"));
    let https = repo_with_origin(
        root.path(),
        "https",
        Some("https://github.com/grace/cobol/"),
    );
    let gitlab = repo_with_origin(root.path(), "gitlab", Some("https://gitlab.com/ada/x.git"));
    let bare = repo_with_origin(root.path(), "bare", None);
    let nested = https.join("src/deep");
    std::fs::create_dir_all(&nested).unwrap();
    let plain = root.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();

    let asked = [
        ("ssh", ssh),
        ("https", https),
        ("nested", nested),
        ("gitlab", gitlab),
        ("bare", bare),
        ("plain", plain),
    ]
    .into_iter()
    .map(|(name, path)| (name.to_owned(), path))
    .collect();
    assert_eq!(
        folder_owners_blocking(asked),
        [
            FolderOwner {
                path: "ssh".into(),
                login: "ada".into()
            },
            FolderOwner {
                path: "https".into(),
                login: "grace".into()
            },
            FolderOwner {
                path: "nested".into(),
                login: "grace".into()
            },
        ]
    );
}

#[test]
fn owner_repo_parses_all_remote_shapes() {
    assert_eq!(
        github_owner_repo("https://github.com/owner/repo.git").as_deref(),
        Some("owner/repo")
    );
    assert_eq!(
        github_owner_repo("git@github.com:owner/repo.git").as_deref(),
        Some("owner/repo")
    );
    assert_eq!(
        github_owner_repo("ssh://git@github.com/owner/repo").as_deref(),
        Some("owner/repo")
    );
    assert_eq!(github_owner_repo("https://gitlab.com/owner/repo.git"), None);
    assert_eq!(github_owner_repo("https://github.com/owner"), None);
    assert_eq!(github_owner_repo("https://github.com/a/b/c"), None);
}
