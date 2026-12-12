use std::path::PathBuf;

use storage::store::Store;
use serde::Serialize;

use super::clones;
use super::git::Git;
use super::remote;

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Requirements {
    pub git: bool,
    pub clone: Option<String>,
    pub remote_reachable: Option<bool>,
    pub problem: Option<String>,
}

pub(crate) fn requirements(
    db: &Store,
    account: &str,
    url: &str,
    check_remote: bool,
    protected: &[PathBuf],
) -> Requirements {
    let mut found = Requirements::default();
    let url = match remote::checked_url(url) {
        Ok(url) => url,
        Err(problem) => {
            found.problem = Some(problem);
            return found;
        }
    };
    let Some(key) = remote::remote_key(&url) else {
        return found;
    };
    let Some(git) = Git::find() else {
        return found;
    };
    found.git = true;
    let checked = match clones::checked_clone(db, &git, account, &key, protected) {
        Ok(checked) => checked,
        Err(problem) => {
            found.problem = Some(problem);
            None
        }
    };
    found.clone = checked
        .as_ref()
        .map(|checked| checked.root.to_string_lossy().into_owned());
    if check_remote {
        let probe = match &checked {
            Some(checked) => git
                .in_dir(&checked.root)
                .arg("ls-remote")
                .arg("--exit-code")
                .arg(&checked.remote)
                .arg("HEAD"),
            None => git
                .plain()
                .args(["ls-remote", "--exit-code", "--"])
                .arg(&url)
                .arg("HEAD"),
        };
        let reached = probe
            .network()
            .timeout(std::time::Duration::from_secs(20))
            .run();
        found.remote_reachable = Some(match reached {
            Ok(_) => true,
            Err(failure) => failure.exited_with(2),
        });
        if let Err(failure) = reached_message(found.remote_reachable, &url) {
            found.problem.get_or_insert(failure);
        }
    }
    found
}

fn reached_message(reached: Option<bool>, url: &str) -> Result<(), String> {
    if reached == Some(false) {
        let place = remote::host_of(url).unwrap_or_else(|| "the repository".into());
        return Err(format!(
            "Git couldn't reach {place}: sign in with Git on this computer first."
        ));
    }
    Ok(())
}
