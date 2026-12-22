use std::path::PathBuf;

#[cfg(not(test))]
pub(crate) fn config_dir() -> PathBuf {
    crate::terminal::session::data_dir()
}

#[cfg(not(test))]
pub(crate) fn state_dir() -> PathBuf {
    crate::terminal::session::data_dir()
}

#[cfg(test)]
pub(crate) fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(crate::terminal::session::data_dir)
}

#[cfg(test)]
pub(crate) fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(crate::terminal::session::data_dir)
}

#[cfg(test)]
pub(crate) fn test_config_env_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    &LOCK
}
