//! The person's own SSH key, for the box at the provider that asks for one. Only its public half is ever read.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;

use crate::files::blocking;

const LIMIT: Duration = Duration::from_secs(20);
const NAMES: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicKey {
    pub(super) public_key: Option<String>,
    pub(super) path: Option<String>,
}

fn is_public_key(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let kind = words.next().unwrap_or_default();
    let known =
        kind.starts_with("ssh-") || kind.starts_with("ecdsa-sha2-") || kind.starts_with("sk-");
    known && words.next().is_some_and(|key| key.len() > 40)
}

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads only the public half of the person's own key, which no folder grant covers"
)]
fn in_folder(folder: &Path) -> Option<PublicKey> {
    NAMES.iter().find_map(|name| {
        let path = folder.join(format!("{name}.pub"));
        let text = std::fs::read_to_string(&path).ok()?;
        let line = text
            .lines()
            .map(str::trim)
            .find(|line| is_public_key(line))?;
        Some(PublicKey {
            public_key: Some(line.to_owned()),
            path: Some(path.to_string_lossy().into_owned()),
        })
    })
}

/// Keys that live in a password manager or on a security key have no file.
async fn in_agent() -> Option<PublicKey> {
    let asked = tokio::process::Command::new("ssh-add")
        .arg("-L")
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(LIMIT, asked).await.ok()?.ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| is_public_key(line))?;
    Some(PublicKey {
        public_key: Some(line.to_owned()),
        path: None,
    })
}

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "makes the folder ssh itself expects, and only looks whether a key is there"
)]
fn room_for_key(folder: &Path) -> Result<PathBuf, String> {
    for name in NAMES {
        if folder.join(name).symlink_metadata().is_ok() {
            return Err(format!(
                "There is already a key at ~/.ssh/{name}, but not its public half. Run \u{201c}ssh-keygen -y -f ~/.ssh/{name}\u{201d} in a terminal to see it."
            ));
        }
    }
    let failed = |error: std::io::Error| format!("Misty couldn\u{2019}t make ~/.ssh: {error}");
    if !folder.is_dir() {
        std::fs::create_dir_all(folder).map_err(failed)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
                .map_err(failed)?;
        }
    }
    Ok(folder.join(NAMES[0]))
}

/// The first key found. `create` makes one only when there is none, and never replaces anything.
pub(super) async fn find(folder: &Path, create: bool) -> Result<PublicKey, String> {
    let at = folder.to_owned();
    if let Some(key) = blocking(move || Ok(in_folder(&at))).await? {
        return Ok(key);
    }
    if let Some(key) = in_agent().await {
        return Ok(key);
    }
    if !create {
        return Ok(PublicKey::default());
    }
    make(folder).await
}

async fn make(folder: &Path) -> Result<PublicKey, String> {
    let at = folder.to_owned();
    let path = blocking(move || room_for_key(&at)).await?;
    let made = tokio::process::Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "misty", "-f"])
        .arg(&path)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let made = tokio::time::timeout(LIMIT, made)
        .await
        .map_err(|_| "Making the key took too long. Try again.".to_owned())?
        .map_err(|error| {
            format!("Misty needs ssh-keygen to make a key, and it didn\u{2019}t start: {error}")
        })?;
    if !made.status.success() {
        return Err(format!(
            "Misty couldn\u{2019}t make a key: {}",
            String::from_utf8_lossy(&made.stderr).trim()
        ));
    }
    let at = folder.to_owned();
    blocking(move || Ok(in_folder(&at)))
        .await?
        .ok_or_else(|| "Misty couldn\u{2019}t read the key it made.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJb1sQvYkF4x4dQb3m0m9yqH3m3m9m2m1m0mNmMmLmKm ana@laptop";

    #[test]
    fn reads_the_public_half_and_never_the_key_itself() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(in_folder(folder.path()), None);
        std::fs::write(folder.path().join("id_rsa"), "PRIVATE").unwrap();
        std::fs::write(folder.path().join("id_ed25519.pub"), "PRIVATE\n").unwrap();
        assert_eq!(in_folder(folder.path()), None);
        std::fs::write(folder.path().join("id_ed25519.pub"), format!("{KEY}\n")).unwrap();
        assert_eq!(
            in_folder(folder.path()).unwrap().public_key.as_deref(),
            Some(KEY)
        );
    }

    #[test]
    fn a_key_without_its_public_half_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("id_ed25519"), "PRIVATE").unwrap();
        assert!(room_for_key(folder.path()).is_err());
        let new = folder.path().join("new/.ssh");
        assert_eq!(room_for_key(&new).unwrap(), new.join("id_ed25519"));
        assert!(new.is_dir());
    }
}
