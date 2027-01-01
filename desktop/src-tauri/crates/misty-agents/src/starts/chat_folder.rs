use super::store;
use misty_core::storage::store::Store;
use rusqlite::params;
use std::path::{Path, PathBuf};

pub const OUTPUTS: &str = "outputs";

pub fn data_dir(db: &Store) -> Option<PathBuf> {
    db.path().parent()?.parent().map(Path::to_path_buf)
}

pub fn chats_root(db: &Store) -> Option<PathBuf> {
    data_dir(db).map(|data| data.join("chats"))
}

pub fn runs_root(db: &Store) -> Option<PathBuf> {
    data_dir(db).map(|data| data.join("runs"))
}

pub fn folder_name(id: &str) -> Result<&str, String> {
    let fine = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    fine.then_some(id)
        .ok_or_else(|| "That chat can't have a folder.".to_string())
}

pub fn is_scratch(db: &Store, folder: &Path) -> bool {
    [chats_root(db), runs_root(db), super::thread_turns::root(db)]
        .into_iter()
        .flatten()
        .any(|root| store::within(folder, &root) && !store::within(&root, folder))
}

pub fn make(folder: &Path) -> Result<(), String> {
    misty_core::files::fs::create_dir_all(folder)
        .map_err(|error| format!("Misty couldn't make {}: {error}", folder.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ =
            misty_core::files::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

pub fn make_working(folder: &Path) -> Result<(), String> {
    make(folder)?;
    misty_core::files::fs::create_dir_all(folder.join(OUTPUTS)).map_err(|error| {
        format!(
            "Misty couldn't make {}: {error}",
            folder.join(OUTPUTS).display()
        )
    })
}

pub fn side_parent(db: &Store, conversation: &str) -> Option<String> {
    db.connect()
        .ok()?
        .query_row(
            "SELECT parent FROM chat_side_chats WHERE thread = ?1",
            params![conversation],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .filter(|parent| folder_name(parent).is_ok())
}

pub fn folder_path(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    let root = chats_root(db).ok_or("Misty couldn't find its data folder.")?;
    let name = folder_name(conversation)?;
    Ok(match side_parent(db, name) {
        Some(parent) => root.join(parent),
        None => root.join(name),
    })
}

pub fn working_folder(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    let folder = folder_path(db, conversation)?;
    make_working(&folder)?;
    Ok(folder)
}
