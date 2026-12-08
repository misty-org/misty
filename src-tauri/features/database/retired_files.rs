use super::environment::AppEnvironmentService;
use super::store::Store;
use file_access::fs;
use std::{
    io,
    path::{Path, PathBuf},
};

const SHARED_FOLDERS: [&str; 3] = ["jobs", "sources", "restore-pending"];
const DONE_MARK: &str = "retired:files";
const SOURCE_SECRETS: &str = "com.misty.sources";
const SCOPES: [&str; 4] = [
    "grant:disk",
    "files:cloud-clients",
    "files:backups",
    "files:thumbnail-cache-limit",
];
const OPENED_FOLDERS: &str = "opened-folder:";

struct Places {
    shared: Vec<PathBuf>,
    index: Option<PathBuf>,
    thumbnails: PathBuf,
}

impl Places {
    fn of(cache_dir: &Path) -> Self {
        Self {
            shared: SHARED_FOLDERS
                .iter()
                .filter_map(|name| file_access::paths::misty_shared_dir(name))
                .collect(),
            index: file_access::paths::misty_home_dir().map(|home| home.join("files-index")),
            thumbnails: cache_dir.join("thumbnails"),
        }
    }

    fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.shared
            .iter()
            .chain(self.index.iter())
            .chain(std::iter::once(&self.thumbnails))
    }
}

pub fn remove_once_in_background(environment: &AppEnvironmentService) {
    let store = environment.store();
    let places = Places::of(&environment.cache_dir());
    let started = std::thread::Builder::new()
        .name("retired-files".into())
        .spawn(move || {
            if let Err(error) = remove_once(&store, &places, forget_source_secrets) {
                eprintln!("Could not remove what Files kept: {error}");
            }
        });
    if let Err(error) = started {
        eprintln!("Could not remove what Files kept: {error}");
    }
}

fn forget_source_secrets() -> io::Result<()> {
    misty_credential_store::delete_service(SOURCE_SECRETS)
}

fn remove_once(
    store: &Store,
    places: &Places,
    forget_secrets: fn() -> io::Result<()>,
) -> Result<(), Box<dyn std::error::Error>> {
    let already_done: bool = store.connect()?.query_row(
        "SELECT EXISTS(SELECT 1 FROM settings_state WHERE scope = ?1)",
        [DONE_MARK],
        |row| row.get(0),
    )?;
    if already_done {
        return Ok(());
    }
    if places.all().any(|place| !place.is_absolute()) {
        return Err("Misty's data folder is not an absolute path".into());
    }
    for place in places.all() {
        remove_folder(place)?;
    }
    forget_secrets()?;
    let connection = store.connect()?;
    for scope in SCOPES {
        connection.execute("DELETE FROM settings_state WHERE scope = ?1", [scope])?;
    }
    connection.execute(
        "DELETE FROM settings_state WHERE substr(scope, 1, length(?1)) = ?1",
        [OPENED_FOLDERS],
    )?;
    connection.execute(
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

    fn nothing_kept() -> io::Result<()> {
        Ok(())
    }

    #[test]
    fn files_leftovers_go_once_and_their_neighbours_stay() {
        let directory = tempfile::tempdir().unwrap();
        let shared = directory.path().join("shared");
        let places = Places {
            shared: vec![shared.join("jobs"), shared.join("sources")],
            index: Some(directory.path().join("home/files-index")),
            thumbnails: directory.path().join("cache/thumbnails"),
        };
        for place in places.all() {
            fs::create_dir_all(place.join("inside")).unwrap();
        }
        fs::create_dir_all(shared.join("versions")).unwrap();
        fs::write(shared.join("versions/keep"), "keep").unwrap();
        let store = Store::in_home(&directory.path().join(".misty"));
        let connection = store.connect().unwrap();
        for scope in ["grant:disk", "opened-folder:/Volumes/Disk", "kept:scope"] {
            connection
                .execute(
                    "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, 'true')",
                    [scope],
                )
                .unwrap();
        }

        remove_once(&store, &places, nothing_kept).unwrap();
        for place in places.all() {
            assert!(!place.exists(), "{} is gone", place.display());
        }
        assert!(shared.join("versions/keep").is_file());
        let left: Vec<String> = connection
            .prepare("SELECT scope FROM settings_state ORDER BY scope")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(left.iter().any(|scope| scope == "kept:scope"));
        assert!(left.iter().any(|scope| scope == DONE_MARK));
        assert!(!left
            .iter()
            .any(|scope| scope == "grant:disk" || scope.starts_with(OPENED_FOLDERS)));

        fs::create_dir_all(shared.join("sources")).unwrap();
        remove_once(&store, &places, nothing_kept).unwrap();
        assert!(shared.join("sources").is_dir());
    }
}
