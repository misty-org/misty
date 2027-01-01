use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub description: String,
    pub argument_hint: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub commands: Option<Vec<Named>>,
    pub skills: Option<Vec<Named>>,
}

pub static REPORTS: LazyLock<Mutex<HashMap<String, Report>>> = LazyLock::new(Default::default);

pub fn report_of(engine: &str) -> Report {
    REPORTS
        .lock()
        .ok()
        .and_then(|reports| reports.get(engine).cloned())
        .unwrap_or_default()
}

pub static FOLDERS: LazyLock<Mutex<Option<HashMap<String, Report>>>> =
    LazyLock::new(Default::default);

pub fn folders_file() -> Option<std::path::PathBuf> {
    super::kept::home().map(|home| home.join("engine-reports.json"))
}

pub fn folder_key(engine: &str, folder: &Path) -> String {
    format!("{engine}\u{0}{}", folder.to_string_lossy())
}

pub fn with_folders<T>(work: impl FnOnce(&mut HashMap<String, Report>) -> T) -> Option<T> {
    let mut held = FOLDERS.lock().ok()?;
    let folders = held.get_or_insert_with(|| {
        folders_file()
            .and_then(|file| misty_core::files::fs::read_to_string(file).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    });
    Some(work(folders))
}

pub fn report_in(engine: &str, folder: Option<&Path>) -> Report {
    let kept = folder.and_then(|folder| {
        with_folders(|folders| folders.get(&folder_key(engine, folder)).cloned()).flatten()
    });
    let latest = report_of(engine);
    match kept {
        Some(kept) => Report {
            commands: kept.commands.or(latest.commands),
            skills: kept.skills.or(latest.skills),
        },
        None => latest,
    }
}
