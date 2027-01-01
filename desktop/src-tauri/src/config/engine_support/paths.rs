// Where the engine layer keeps its own files. In Misty that is a folder inside Misty's data root
// (`~/.misty/shared/engines`), set once at startup; structured data lives in misty.db instead of
// a separate database.

pub(crate) use misty_agents::starts::config::engine_support::paths::*;

#[cfg(test)]
pub use crate::config::support::HOME_ENV_LOCK;

pub fn ensure_dirs() -> std::io::Result<()> {
    misty_core::files::fs::create_dir_all(app_home())
}
