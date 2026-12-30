use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::Serialize;

use crate::files::paths;

#[derive(Clone)]
pub struct AppEnvironmentService {
    inner: Arc<AppEnvironment>,
}

#[derive(Debug, Clone)]
pub struct AppEnvironment {
    pub home_dir: PathBuf,
    pub misty_root: PathBuf,
    pub misty_dir: PathBuf,
    pub cache_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEnvironmentSnapshot {
    pub home_dir: String,
}

impl AppEnvironmentService {
    pub fn new_with_data_root(data_root: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(AppEnvironment::load(data_root)),
        }
    }

    pub fn snapshot(&self) -> AppEnvironmentSnapshot {
        self.inner.snapshot()
    }

    pub fn store(&self) -> crate::storage::store::Store {
        crate::storage::store::Store::in_home(&self.inner.misty_dir)
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.inner.cache_dir.clone()
    }

    pub fn misty_dir(&self) -> PathBuf {
        self.inner.misty_dir.clone()
    }

    pub fn misty_root(&self) -> PathBuf {
        self.inner.misty_root.clone()
    }
}

impl AppEnvironment {
    fn load(data_root: Option<PathBuf>) -> Self {
        let (home_dir, misty_root) = match data_root {
            Some(dir) => {
                let root = paths::misty_root_in(&dir);
                (dir, root)
            }
            None => {
                let home = resolve_home_dir().unwrap_or_default();
                let root = paths::misty_root_dir().unwrap_or_else(|| home.join(".misty"));
                (home, root)
            }
        };
        let misty_dir = misty_root.join(paths::profile().relative());
        let cache_dir = misty_dir.join("cache");

        Self {
            home_dir,
            misty_root,
            misty_dir,
            cache_dir,
        }
    }

    fn snapshot(&self) -> AppEnvironmentSnapshot {
        AppEnvironmentSnapshot {
            home_dir: display_path(&self.home_dir),
        }
    }
}

fn resolve_home_dir() -> Option<PathBuf> {
    paths::misty_data_root()
}

fn display_path(path: &Path) -> String {
    clean_display_path(path.display().to_string().as_str())
}

#[cfg(windows)]
fn clean_display_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        path.to_string()
    }
}

#[cfg(not(windows))]
fn clean_display_path(path: &str) -> String {
    path.to_string()
}
