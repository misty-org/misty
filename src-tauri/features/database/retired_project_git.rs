use super::environment::AppEnvironmentService;
use super::store::Store;
use file_access::fs;
use std::{io, path::Path};

const FOLDERS: [&str; 2] = ["project-worktrees", "project-live"];
const DONE_MARK: &str = "retired:project-git";

pub fn remove_once_in_background(environment: &AppEnvironmentService) {
    let store = environment.store();
    let cache_dir = environment.cache_dir();
    let started = std::thread::Builder::new()
        .name("retired-project-git".into())
        .spawn(move || {
            if let Err(error) = remove_once(&store, &cache_dir) {
                eprintln!("Could not remove old Project branch folders: {error}");
            }
        });
    if let Err(error) = started {
        eprintln!("Could not remove old Project branch folders: {error}");
    }
}

fn remove_once(store: &Store, cache_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let already_done: bool = store.connect()?.query_row(
        "SELECT EXISTS(SELECT 1 FROM settings_state WHERE scope = ?1)",
        [DONE_MARK],
        |row| row.get(0),
    )?;
    if already_done {
        return Ok(());
    }
    if !cache_dir.is_absolute() {
        return Err("Misty's data folder is not an absolute path".into());
    }
    for name in FOLDERS {
        remove_folder(&cache_dir.join(name))?;
    }
    store.connect()?.execute(
        "INSERT OR IGNORE INTO settings_state (scope, revision, document) VALUES (?1, 1, 'true')",
        [DONE_MARK],
    )?;
    Ok(())
}

fn remove_folder(folder: &Path) -> io::Result<()> {
    match fs::symlink_metadata(folder) {
        Ok(metadata) if metadata.file_type().is_dir() => fs::remove_dir_all(folder),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;

    #[test]
    fn the_branch_folders_go_once_and_their_neighbours_stay() {
        let directory = tempfile::tempdir().unwrap();
        let cache = directory.path().join("cache");
        for name in FOLDERS {
            fs::create_dir_all(cache.join(name).join("p1")).unwrap();
        }
        fs::create_dir_all(cache.join("chats")).unwrap();
        fs::write(cache.join("chats/keep"), "keep").unwrap();
        let store = Store::in_home(&directory.path().join(".misty"));

        remove_once(&store, &cache).unwrap();
        for name in FOLDERS {
            assert!(!cache.join(name).exists(), "{name} is gone");
        }
        assert!(cache.join("chats/keep").is_file());

        fs::create_dir_all(cache.join("project-live")).unwrap();
        remove_once(&store, &cache).unwrap();
        assert!(cache.join("project-live").is_dir());
    }
}
