//! Whether the provider's program is there and signed in, in words a person can act on.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{augmented_cli_path, detect_forge};

/// What to fix on this computer before GitHub or GitLab can answer. Nothing when it's set up, so
/// that the real reason of a failure is shown.
pub(super) fn missing(root: &Path) -> Option<String> {
    missing_in(root, &augmented_cli_path())
}

fn missing_in(root: &Path, path: &str) -> Option<String> {
    let (site, program, args): (_, _, &[&str]) = match detect_forge(root) {
        // Its answer is only whether there is a sign-in. The sign-in goes nowhere.
        "github" => ("GitHub", "gh", &["auth", "token"]),
        "gitlab" => ("GitLab", "glab", &["auth", "status"]),
        _ => return None,
    };
    let Ok(found) = which::which_in(program, Some(path), root) else {
        return Some(format!(
            "{site}'s program ({program}) isn't installed on this computer. Install it there and \
             sign in with `{program} auth login`."
        ));
    };
    let signed_in = Command::new(found)
        .args(args)
        .current_dir(root)
        .env("PATH", path)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    // `glab` asks GitLab whether the sign-in still works, so being offline looks the same.
    let or = if program == "glab" {
        ", or it can't reach GitLab"
    } else {
        ""
    };
    (!signed_in).then(|| {
        format!(
            "{site}'s program ({program}) isn't signed in on this computer{or}. To sign in, run \
             `{program} auth login` there."
        )
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn says_what_to_fix_and_nothing_when_it_is_set_up() {
        let root = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(root.path()).unwrap();
        repo.remote("origin", "git@gitlab.com:team/app.git")
            .unwrap();
        let programs = tempfile::tempdir().unwrap();
        let path = programs.path().to_str().unwrap();
        let said = missing_in(root.path(), path).unwrap();
        assert!(said.contains("glab") && said.contains("isn't installed on this computer"));

        let glab = programs.path().join("glab");
        let install = |script: &str| {
            std::fs::write(&glab, script).unwrap();
            std::fs::set_permissions(&glab, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        install("#!/bin/sh\necho secret-words >&2\nexit 1\n");
        let said = missing_in(root.path(), path).unwrap();
        assert!(said.contains("isn't signed in on this computer") && !said.contains("secret"));
        install("#!/bin/sh\nexit 0\n");
        assert_eq!(missing_in(root.path(), path), None);
    }
}
