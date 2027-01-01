use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::path::PathBuf;

/// Held by a test that changes the home folder's variables or reads what is in it.
#[cfg(test)]
pub(crate) static HOME_ENV_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

pub fn home_dir() -> PathBuf {
    #[cfg(any(test, feature = "test-fixtures"))]
    {
        if let Some(home) = std::env::var_os("MISTY_TEST_ENGINE_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn expand_user_path(text: &str) -> PathBuf {
    if text == "~" {
        return home_dir();
    }
    if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        return home_dir().join(rest);
    }
    PathBuf::from(text)
}

pub fn engine_home(env_key: Option<&str>, default_dir: &str) -> PathBuf {
    if let Some(key) = env_key {
        if let Some(value) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            return expand_user_path(&value.to_string_lossy());
        }
    }
    home_dir().join(default_dir)
}

pub fn codex_home() -> PathBuf {
    engine_home(Some("CODEX_HOME"), ".codex")
}

pub fn claude_home() -> PathBuf {
    engine_home(Some("CLAUDE_CONFIG_DIR"), ".claude")
}

pub fn engine_config_locations() -> (Vec<PathBuf>, Vec<(PathBuf, &'static str)>) {
    let home = home_dir();
    let folders = vec![
        claude_home(),
        codex_home(),
        home.join(".cache").join("codex-runtimes"),
        home.join(".gemini"),
        home.join(".agents"),
        home.join(".grok"),
    ];
    let files = vec![
        (home.clone(), ".claude.json"),
        (home.clone(), ".mcp.json"),
        (home, ".npmrc"),
    ];
    (folders, files)
}

pub fn allow_engine_config_locations() {
    let (folders, files) = engine_config_locations();
    for folder in folders {
        misty_core::files::allow_engine_config_folder(&folder);
    }
    for (folder, name) in files {
        misty_core::files::allow_engine_config_file(&folder, name);
    }
}

pub fn store() -> misty_core::storage::store::Store {
    #[cfg(any(test, feature = "test-fixtures"))]
    {
        if let Some(home) = std::env::var_os("MISTY_TEST_ENGINE_HOME").filter(|v| !v.is_empty()) {
            return misty_core::storage::store::Store::at(
                PathBuf::from(home).join(".misty").join("misty.db"),
            );
        }
    }
    if let Some(store) = crate::starts::kept::store() {
        return store;
    }
    let home =
        misty_core::files::paths::misty_home_dir().unwrap_or_else(|| home_dir().join(".misty"));
    misty_core::storage::store::Store::in_home(&home)
}

pub fn connect() -> Result<rusqlite::Connection, String> {
    let connection = store().connect().map_err(|e| e.to_string())?;
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS engine_config_values (
                 key TEXT PRIMARY KEY NOT NULL,
                 value TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             ) WITHOUT ROWID;",
        )
        .map_err(|e| e.to_string())?;
    Ok(connection)
}

pub fn load_value<T: DeserializeOwned>(key: &str) -> Result<Option<T>, String> {
    use rusqlite::OptionalExtension;
    let connection = connect()?;
    let raw: Option<String> = connection
        .query_row(
            "SELECT value FROM engine_config_values WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match raw {
        Some(raw) => serde_json::from_str(&raw)
            .map(Some)
            .map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

#[cfg(not(any(test, feature = "test-fixtures")))]
pub const CHANNEL_KEY_SERVICE: &str = "com.mistysys.desktop";

#[cfg(not(any(test, feature = "test-fixtures")))]
pub fn channel_entry(account: &str) -> String {
    format!("engine-channels/{account}")
}

#[cfg(not(any(test, feature = "test-fixtures")))]
pub fn load_secret(account: &str) -> Result<Option<String>, String> {
    crate::starts::kept::secret(CHANNEL_KEY_SERVICE, &channel_entry(account))
        .map_err(|_| "The key couldn't be read from the keychain.".to_string())
}

#[cfg(not(any(test, feature = "test-fixtures")))]
pub fn store_secret(account: &str, value: &str) -> Result<(), String> {
    misty_core::storage::keychain::store(CHANNEL_KEY_SERVICE, &channel_entry(account), value)
        .map_err(|_| "The key couldn't be saved to the keychain.".to_string())
}

#[cfg(not(any(test, feature = "test-fixtures")))]
pub fn delete_secret(account: &str) -> Result<(), String> {
    misty_core::storage::keychain::delete(CHANNEL_KEY_SERVICE, &channel_entry(account))
        .map_err(|_| "The key couldn't be removed from the keychain.".to_string())
}

/// Tests keep keys in memory, never in the person's keychain.
#[cfg(any(test, feature = "test-fixtures"))]
mod secrets {
    use std::collections::HashMap;

    static KEPT: parking_lot::Mutex<Option<HashMap<String, String>>> =
        parking_lot::Mutex::new(None);

    pub fn load_secret(account: &str) -> Result<Option<String>, String> {
        Ok(KEPT
            .lock()
            .as_ref()
            .and_then(|kept| kept.get(account).cloned()))
    }

    pub fn store_secret(account: &str, value: &str) -> Result<(), String> {
        KEPT.lock()
            .get_or_insert_with(HashMap::new)
            .insert(account.to_owned(), value.to_owned());
        Ok(())
    }

    pub fn delete_secret(account: &str) -> Result<(), String> {
        if let Some(kept) = KEPT.lock().as_mut() {
            kept.remove(account);
        }
        Ok(())
    }

    pub fn clear_secrets() {
        *KEPT.lock() = None;
    }
}
#[cfg(any(test, feature = "test-fixtures"))]
pub use secrets::{clear_secrets, delete_secret, load_secret, store_secret};

pub fn search_path() -> std::ffi::OsString {
    crate::starts::resolve::search_path()
}

pub fn child_env() -> HashMap<String, String> {
    let mut env = super::proxy::proxy_env();
    env.insert(
        "PATH".to_string(),
        search_path().to_string_lossy().into_owned(),
    );
    env
}
