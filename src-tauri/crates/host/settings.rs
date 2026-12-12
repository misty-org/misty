use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use protocol::HostSettingsPatch;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Kept {
    pub sounds: bool,
    pub notices: bool,
    pub remote_control: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            sounds: true,
            notices: true,
            remote_control: false,
        }
    }
}

pub(crate) struct Settings {
    path: PathBuf,
    kept: Mutex<Kept>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Settings {
    pub(crate) fn load(path: PathBuf) -> Self {
        let kept = crate::herdr::persist::io::load_json(&path).unwrap_or_default();
        Self {
            path,
            kept: Mutex::new(kept),
        }
    }

    pub(crate) fn kept(&self) -> Kept {
        lock(&self.kept).clone()
    }

    pub(crate) fn apply(&self, patch: HostSettingsPatch) -> std::io::Result<()> {
        if patch.sounds.is_none() && patch.notices.is_none() && patch.remote_control.is_none() {
            return Ok(());
        }
        let mut kept = lock(&self.kept);
        if let Some(sounds) = patch.sounds {
            kept.sounds = sounds;
        }
        if let Some(notices) = patch.notices {
            kept.notices = notices;
        }
        if let Some(remote) = patch.remote_control {
            kept.remote_control = remote;
        }
        crate::herdr::persist::io::save_json_to_path(&self.path, &*kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_keep_sounds_notices_and_remote_control() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        let settings = Settings::load(path.clone());
        assert_eq!(settings.kept(), Kept::default());
        settings
            .apply(HostSettingsPatch {
                sounds: Some(false),
                notices: Some(false),
                remote_control: None,
            })
            .unwrap();
        let again = Settings::load(path);
        assert!(!again.kept().sounds);
        assert!(!again.kept().notices);
        assert!(!again.kept().remote_control);
    }
}
