//! Small files that carry a secret to a program Misty starts, such as the settings with its token
//! for Misty's tools. Every program on the computer can read another one's arguments, so a secret
//! never goes there.
//!
//! Each Misty process keeps its files in a folder of its own, open only to the person's account,
//! and holds a lock in it for as long as it runs. A folder whose lock is free was left behind by
//! one that is gone, and is removed.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "writes Misty's own files into its own private folder"
)]

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;
use tempfile::TempDir;

const LOCK: &str = "lock";

/// One file, removed when the program it is for has ended.
#[derive(Debug)]
pub struct PrivateFile(PathBuf);

impl PrivateFile {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for PrivateFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The folder that holds `.misty`.
pub(crate) fn data_root() -> Option<PathBuf> {
    ["MISTY_DATA_ROOT", "HOME", "USERPROFILE"]
        .into_iter()
        .find_map(std::env::var_os)
        .map(PathBuf::from)
}

/// Where every Misty process keeps its folder. No agent may read in here.
pub fn home() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("misty-agent-config-{}", std::process::id()));
    }
    data_root()
        .map(|root| root.join(".misty").join("shared").join("agent-config"))
        .unwrap_or_else(|| std::env::temp_dir().join("misty-agent-config"))
}

struct Folder {
    dir: TempDir,
    _lock: File,
}

fn open_new(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn make_private(home: &Path) -> io::Result<()> {
    std::fs::create_dir_all(home)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Held while a folder is made or old ones are removed, so nobody removes one that is being made.
fn turn_in(home: &Path) -> io::Result<File> {
    make_private(home)?;
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.join(LOCK))?;
    lock.lock()?;
    Ok(lock)
}

fn remove_left_behind(home: &Path) {
    let Ok(folders) = std::fs::read_dir(home) else {
        return;
    };
    for folder in folders.flatten().filter(|entry| {
        entry
            .file_type()
            .is_ok_and(|kind| kind.is_dir() && !kind.is_symlink())
    }) {
        let folder = folder.path();
        let free = match File::open(folder.join(LOCK)) {
            Ok(lock) => lock.try_lock().is_ok(),
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        };
        if free {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

fn new_folder(home: &Path) -> io::Result<Folder> {
    let _turn = turn_in(home)?;
    remove_left_behind(home);
    let mut folder = tempfile::Builder::new();
    folder.prefix("run-");
    #[cfg(unix)]
    let private = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::Permissions::from_mode(0o700)
    };
    #[cfg(unix)]
    folder.permissions(private);
    let dir = folder.tempdir_in(home)?;
    let lock = open_new(&dir.path().join(LOCK))?;
    lock.lock()?;
    Ok(Folder { dir, _lock: lock })
}

fn write_in(folder: &Path, value: &Value) -> io::Result<PrivateFile> {
    let named = tempfile::Builder::new()
        .prefix("config-")
        .suffix(".json")
        .make_in(folder, open_new)?;
    let (mut file, path) = named.keep().map_err(|error| error.error)?;
    let written = PrivateFile(path);
    file.write_all(&serde_json::to_vec(value)?)?;
    Ok(written)
}

/// One folder, removed with everything in it when the program it is for has ended.
#[derive(Debug)]
pub struct PrivateFolder(PathBuf);

impl PrivateFolder {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs in this process's own folder, which is made when it isn't there.
fn in_mine<T>(make: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    static MINE: Mutex<Option<Folder>> = Mutex::new(None);
    let mut mine = MINE.lock().unwrap_or_else(|held| held.into_inner());
    let kept = mine.take().filter(|folder| folder.dir.path().is_dir());
    let folder = match kept {
        Some(folder) => folder,
        None => new_folder(&home())?,
    };
    let made = make(folder.dir.path());
    *mine = Some(folder);
    made
}

/// Writes one file for a program that is about to start.
pub fn write_json(value: &Value) -> io::Result<PrivateFile> {
    in_mine(|mine| write_in(mine, value))
}

/// Makes one folder for a program that is about to start.
pub fn folder() -> io::Result<PrivateFolder> {
    in_mine(|mine| {
        let mut made = tempfile::Builder::new();
        made.prefix("g-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            made.permissions(std::fs::Permissions::from_mode(0o700));
        }
        Ok(PrivateFolder(made.tempdir_in(mine)?.keep()))
    })
}

/// Removes what processes that are gone left behind. Called when Misty starts.
pub fn sweep() {
    sweep_in(&home());
}

fn sweep_in(home: &Path) {
    if home.is_dir() {
        if let Ok(_turn) = turn_in(home) {
            remove_left_behind(home);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_file_is_only_the_person_s_and_goes_when_its_program_ends() {
        let written = write_json(&json!({ "token": "secret" })).unwrap();
        let path = written.path().to_path_buf();
        assert_eq!(std::fs::read(&path).unwrap(), br#"{"token":"secret"}"#);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&path), 0o600);
            assert_eq!(mode(path.parent().unwrap()), 0o700);
            assert_eq!(mode(&home()), 0o700);
        }
        drop(written);
        assert!(!path.exists());
    }

    #[test]
    fn only_folders_of_processes_that_are_gone_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("agent-config");
        let running = new_folder(&home).unwrap();
        let kept = write_in(running.dir.path(), &json!({})).unwrap();
        let gone = home.join("run-gone");
        std::fs::create_dir_all(&gone).unwrap();
        std::fs::write(gone.join(LOCK), "").unwrap();
        std::fs::write(gone.join("config-1.json"), "secret").unwrap();
        std::fs::create_dir_all(home.join("run-unlocked")).unwrap();

        sweep_in(&home);

        assert!(!gone.exists());
        assert!(!home.join("run-unlocked").exists());
        assert!(kept.path().exists());
        sweep_in(&dir.path().join("nowhere"));
        assert!(!dir.path().join("nowhere").exists());
    }
}
