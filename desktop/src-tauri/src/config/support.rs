// What the code.

pub(crate) use misty_agents::starts::config::support::*;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub use misty_core::clock::now_ms;
use serde::Serialize;

#[cfg(test)]
pub static HOME_ENV_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

#[cfg(test)]
pub struct TestHome {
    _lock: parking_lot::MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

#[cfg(test)]
impl TestHome {
    const KEYS: [&'static str; 3] = ["MISTY_TEST_ENGINE_HOME", "CLAUDE_CONFIG_DIR", "CODEX_HOME"];

    pub fn set(home: &Path) -> Self {
        let lock = HOME_ENV_LOCK.lock();
        let saved = Self::KEYS
            .iter()
            .map(|key| (*key, std::env::var_os(key)))
            .collect();
        std::env::set_var("MISTY_TEST_ENGINE_HOME", home);
        for key in &Self::KEYS[1..] {
            std::env::remove_var(key);
        }
        Self { _lock: lock, saved }
    }
}

#[cfg(test)]
impl Drop for TestHome {
    fn drop(&mut self) {
        for (key, value) in &self.saved {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

pub fn app_home() -> PathBuf {
    #[cfg(test)]
    {
        if let Some(home) = std::env::var_os("MISTY_TEST_ENGINE_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home).join(".misty").join("engine-config");
        }
    }
    misty_core::files::paths::misty_home_dir()
        .unwrap_or_else(|| home_dir().join(".misty"))
        .join("engine-config")
}

pub fn ensure_allowed(path: &str) -> Result<PathBuf, String> {
    if path.trim().is_empty() {
        return Err("No folder was given.".to_string());
    }
    let path = PathBuf::from(path);
    misty_core::files::check(&path, misty_core::files::Access::Read).map_err(|_| {
        "Misty doesn't have access to this folder. Link it to a Space first.".to_string()
    })?;
    Ok(misty_core::files::fs::canonicalize(&path).unwrap_or(path))
}

pub fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    let target = write_target(path)?;
    let dir = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !misty_core::files::fs::is_dir(dir) {
        misty_core::files::fs::create_dir_all(dir)
            .map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(
        "{name}.misty-{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));
    let result = write_staged(&tmp, &target, content).and_then(|()| {
        misty_core::files::fs::rename(&tmp, &target)
            .map_err(|e| format!("rename {}: {e}", target.display()))
    });
    if result.is_err() {
        let _ = misty_core::files::fs::remove_file(&tmp);
    }
    result
}

fn write_target(path: &Path) -> Result<PathBuf, String> {
    let is_link = misty_core::files::fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false);
    if !is_link {
        return Ok(path.to_path_buf());
    }
    if let Ok(resolved) = misty_core::files::fs::canonicalize(path) {
        return Ok(resolved);
    }
    let link = misty_core::files::fs::read_link(path)
        .map_err(|e| format!("read link {}: {e}", path.display()))?;
    Ok(match path.parent() {
        Some(parent) if link.is_relative() => parent.join(link),
        _ => link,
    })
}

fn write_staged(tmp: &Path, target: &Path, content: &str) -> Result<(), String> {
    use std::io::Write;
    let mut file = misty_core::files::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let owner_exec = misty_core::files::fs::metadata(target)
            .map(|meta| meta.permissions().mode() & 0o100)
            .unwrap_or(0);
        misty_core::files::fs::set_permissions(
            tmp,
            std::fs::Permissions::from_mode(0o600 | owner_exec),
        )
        .map_err(|e| format!("chmod {}: {e}", tmp.display()))?;
    }
    #[cfg(not(unix))]
    let _ = target;
    file.write_all(content.as_bytes())
        .map_err(|e| format!("write {}: {e}", tmp.display()))
}

pub fn save_value<T: Serialize + ?Sized>(key: &str, value: &T) -> Result<(), String> {
    let raw = serde_json::to_string(value).map_err(|e| e.to_string())?;
    connect()?
        .execute(
            "INSERT INTO engine_config_values (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            rusqlite::params![key, raw, now_ms()],
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
}

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

pub fn set_app(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
}

#[cfg(windows)]
pub fn hide_console(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(windows)]
pub fn hide_console_tokio(command: &mut tokio::process::Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(unix)]
pub fn kill_process_group(pid: u32) {
    // SAFETY: kill with a negated process group id signals the group; no memory is touched.
    unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
}

#[cfg(not(unix))]
pub fn kill_process_group(pid: u32) {
    let mut command = std::process::Command::new("taskkill");
    command
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    hide_console(&mut command);
    if let Ok(mut killer) = command.spawn() {
        let _ = killer.wait();
    }
}

pub fn find_program(name: &str) -> Option<PathBuf> {
    (crate::config::host::host().find_program)(name)
}

pub fn http_client() -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    super::proxy::apply_to_client(
        reqwest::Client::builder()
            .user_agent(format!("Misty/{}", crate::config::host::version()))
            .timeout(std::time::Duration::from_secs(30)),
    )
    .build()
    .map_err(|e| e.to_string())
}
