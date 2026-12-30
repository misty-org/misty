use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use misty_core::protocol::{HostSettingsPatch, NotificationSeverity, Sound};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Kept {
    pub sounds: bool,
    pub agent_finished: bool,
    pub agent_needs_input: bool,
    pub notices: bool,
    pub remote_control: bool,
    pub notify_needs_action: bool,
    pub notify_failure: bool,
    pub notify_done: bool,
    pub notify_info: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            sounds: true,
            agent_finished: true,
            agent_needs_input: true,
            notices: true,
            remote_control: false,
            notify_needs_action: true,
            notify_failure: true,
            notify_done: true,
            notify_info: false,
        }
    }
}

impl Kept {
    pub(crate) fn sound_enabled(&self, sound: Sound) -> bool {
        self.sounds
            && match sound {
                Sound::Done => self.agent_finished,
                Sound::Request => self.agent_needs_input,
            }
    }

    pub(crate) fn severity_enabled(&self, severity: NotificationSeverity) -> bool {
        self.notices
            && match severity {
                NotificationSeverity::NeedsAction => self.notify_needs_action,
                NotificationSeverity::Failure => self.notify_failure,
                NotificationSeverity::Done => self.notify_done,
                NotificationSeverity::Info => self.notify_info,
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
        let kept = crate::host::terminal::persist::io::load_json(&path).unwrap_or_default();
        Self {
            path,
            kept: Mutex::new(kept),
        }
    }

    pub(crate) fn kept(&self) -> Kept {
        lock(&self.kept).clone()
    }

    pub(crate) fn apply(&self, patch: HostSettingsPatch) -> std::io::Result<()> {
        if patch == HostSettingsPatch::default() {
            return Ok(());
        }
        let mut current = lock(&self.kept);
        let mut kept = current.clone();
        if let Some(sounds) = patch.sounds {
            kept.sounds = sounds;
        }
        if let Some(enabled) = patch.agent_finished {
            kept.agent_finished = enabled;
        }
        if let Some(enabled) = patch.agent_needs_input {
            kept.agent_needs_input = enabled;
        }
        if let Some(notices) = patch.notices {
            kept.notices = notices;
        }
        if let Some(remote) = patch.remote_control {
            kept.remote_control = remote;
        }
        if let Some(enabled) = patch.notify_needs_action {
            kept.notify_needs_action = enabled;
        }
        if let Some(enabled) = patch.notify_failure {
            kept.notify_failure = enabled;
        }
        if let Some(enabled) = patch.notify_done {
            kept.notify_done = enabled;
        }
        if let Some(enabled) = patch.notify_info {
            kept.notify_info = enabled;
        }
        crate::host::terminal::persist::io::save_json_to_path(&self.path, &kept)?;
        *current = kept;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_settings_keep_both_sounds_and_remember_individual_changes() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        std::fs::write(&path, r#"{"sounds":true,"notices":false}"#).unwrap();
        let settings = Settings::load(path.clone());
        assert!(settings.kept().sound_enabled(Sound::Done));
        assert!(settings.kept().sound_enabled(Sound::Request));
        settings
            .apply(HostSettingsPatch {
                agent_needs_input: Some(false),
                ..Default::default()
            })
            .unwrap();
        let kept = Settings::load(path).kept();
        assert!(kept.sound_enabled(Sound::Done));
        assert!(!kept.sound_enabled(Sound::Request));
        assert!(!kept.notices);
    }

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
                ..Default::default()
            })
            .unwrap();
        let again = Settings::load(path);
        assert!(!again.kept().sounds);
        assert!(!again.kept().notices);
        assert!(!again.kept().remote_control);
    }

    #[test]
    fn per_severity_flags_default_and_persist() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        let settings = Settings::load(path.clone());
        let kept = settings.kept();
        assert!(kept.severity_enabled(NotificationSeverity::NeedsAction));
        assert!(kept.severity_enabled(NotificationSeverity::Failure));
        assert!(kept.severity_enabled(NotificationSeverity::Done));
        assert!(!kept.severity_enabled(NotificationSeverity::Info));
        settings
            .apply(HostSettingsPatch {
                notify_done: Some(false),
                notify_info: Some(true),
                ..Default::default()
            })
            .unwrap();
        let reloaded = Settings::load(path).kept();
        assert!(!reloaded.severity_enabled(NotificationSeverity::Done));
        assert!(reloaded.severity_enabled(NotificationSeverity::Info));
    }
}
