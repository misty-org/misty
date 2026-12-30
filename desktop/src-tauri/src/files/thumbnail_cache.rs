use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

use tauri::{AppHandle, Manager, Runtime};

const MB: u64 = 1024 * 1024;
const LIMIT: u64 = 512 * MB;
const TRIM_TO_PERCENT: u64 = 90;

static USED: Mutex<Option<u64>> = Mutex::new(None);

pub(crate) struct ThumbnailCache {
    pub dir: PathBuf,
}

impl ThumbnailCache {
    pub(crate) fn of<R: Runtime>(app: &AppHandle<R>) -> Option<Self> {
        let runtime = app.try_state::<crate::app::runtime::MistyRuntime>()?;
        Some(Self {
            dir: runtime.environment.cache_dir().join("thumbnails"),
        })
    }

    #[cfg(test)]
    pub(crate) fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub(crate) fn touched(&self, kept: &Path) {
        if let Ok(file) = misty_core::files::fs::OpenOptions::new()
            .write(true)
            .open(kept)
        {
            let _ = file.set_modified(SystemTime::now());
        }
    }

    pub(crate) fn added(&self, bytes: u64) {
        let mut used = USED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let total = match *used {
            Some(total) => total + bytes,
            None => held(&self.dir).1,
        };
        *used = Some(if total > LIMIT {
            trim(&self.dir, LIMIT)
        } else {
            total
        });
    }
}

fn held(dir: &Path) -> (Vec<(SystemTime, u64, PathBuf)>, u64) {
    let Ok(entries) = misty_core::files::fs::read_dir(dir) else {
        return (Vec::new(), 0);
    };
    let mut kept: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            meta.is_file().then(|| {
                (
                    meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    meta.len(),
                    entry.path(),
                )
            })
        })
        .collect();
    kept.sort_by_key(|(used, _, _)| *used);
    let total = kept.iter().map(|(_, bytes, _)| bytes).sum();
    (kept, total)
}

fn trim(dir: &Path, limit: u64) -> u64 {
    let (kept, mut total) = held(dir);
    let goal = limit.saturating_mul(TRIM_TO_PERCENT) / 100;
    for (_, bytes, path) in kept {
        if total <= goal {
            break;
        }
        if misty_core::files::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(bytes);
        }
    }
    total
}

#[cfg(test)]
mod tests {
    #![allow(clippy::disallowed_methods)]
    use super::*;

    #[test]
    fn a_trim_removes_the_thumbnails_used_longest_ago_first() {
        let dir = std::env::temp_dir().join(format!("misty-thumbnail-trim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = SystemTime::now();
        for (index, name) in ["old", "middle", "new"].into_iter().enumerate() {
            let path = dir.join(name);
            std::fs::write(&path, vec![0u8; 100]).unwrap();
            let used = now - std::time::Duration::from_secs(300 - 100 * index as u64);
            misty_core::files::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(used)
                .unwrap();
        }
        assert_eq!(trim(&dir, 230), 200);
        assert!(!dir.join("old").exists());
        assert!(dir.join("middle").exists());
        assert!(dir.join("new").exists());
        assert_eq!(trim(&dir, 100), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
