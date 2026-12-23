//! Pull requests of a project asked from another device, with a stand-in for GitHub's program. It
//! changes `PATH`, so it is a program of its own.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use project::{LocalProjectAccess, ProjectAccess, ProjectRequest, ProjectResponse};
use serde_json::{json, Value};

fn ask(root: &Path, command: &str, args: Value) -> Result<Value, String> {
    let request = ProjectRequest::Forge {
        command: command.into(),
        args,
    };
    match LocalProjectAccess::new(root).execute(request)? {
        ProjectResponse::Forge(answer) => Ok(answer),
        other => panic!("{other:?}"),
    }
}

#[test]
fn uses_the_open_folder_and_this_computers_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let programs = base.join("bin");
    std::fs::create_dir(&programs).unwrap();
    let token = format!("gh{}_{}", 'o', "a1B2".repeat(9));
    let install = |script: &str| {
        let gh = programs.join("gh");
        let script = format!(
            "#!/bin/sh\necho \"$(pwd) $*\" >> {}\n{script}\n",
            base.join("log").display()
        );
        std::fs::write(&gh, script).unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let own = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{own}", programs.display()));

    let [root, other] = ["app", "other"].map(|name| {
        let root = base.join(name);
        let repo = git2::Repository::init(&root).unwrap();
        repo.remote(
            "origin",
            &format!("https://me:{token}@github.com/acme/{name}.git"),
        )
        .unwrap();
        root
    });

    install(
        r#"case "$1" in
  auth) echo TOKEN ;;
  pr) echo '[{"number":7,"title":"Fix","state":"OPEN","url":"https://github.com/acme/app/pull/7"}]' ;;
esac"#,
    );
    // The page's own idea of the folder is not used.
    let args = json!({ "folder": other, "state": "open" });
    let list = ask(&root, "repo_pr_list", args).unwrap();
    assert_eq!(list[0]["number"], 7);
    let log = std::fs::read_to_string(base.join("log")).unwrap();
    assert!(log
        .lines()
        .all(|line| line.starts_with(&format!("{} ", root.display()))));

    // Signed in, so the real reason is kept, without the sign-in in it.
    install(&format!(
        r#"[ "$1" = auth ] && exit 0; echo "https://me:{token}@github.com said no to {token}" >&2; exit 1"#
    ));
    let said = ask(&root, "repo_pr_list", json!({})).unwrap_err();
    assert!(said.contains("said no") && !said.contains(&token), "{said}");

    install("echo nothing >&2; exit 1");
    let said = ask(&root, "repo_pr_list", json!({})).unwrap_err();
    assert!(said.contains("isn't signed in on this computer"), "{said}");

    // Comes from a newer Misty.
    let said = ask(&root, "repo_pr_fly", json!({})).unwrap_err();
    assert!(said.contains("Update Misty"), "{said}");

    let ProjectResponse::GitRemotes(remotes) = LocalProjectAccess::new(&root)
        .execute(ProjectRequest::GitRemotesList)
        .unwrap()
    else {
        panic!("remotes");
    };
    assert_eq!(remotes[0].fetch_url, "https://github.com/acme/app.git");
}
