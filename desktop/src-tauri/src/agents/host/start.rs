//! Starting the host program on each platform, and waiting for its socket.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use misty_core::protocol::SessionPaths;

#[cfg(windows)]
use super::APP_VERSION;

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn start(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    misty_core::protocol::login_item::install(paths, program)?;
    misty_core::protocol::login_item::start(paths)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn restart_platform(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    misty_core::protocol::login_item::restart(paths, program)
}

#[cfg(windows)]
pub(super) fn start(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    let program = misty_core::protocol::login_item::versioned_copy(program, APP_VERSION)?;
    misty_core::protocol::login_item::install(paths, &program)?;
    misty_core::protocol::login_item::start_program(paths, &program)
}

#[cfg(windows)]
pub(super) fn restart_platform(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    start(paths, program)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(super) fn start(_paths: &SessionPaths, _program: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(
        "the agents host runs on macOS, Windows and Linux",
    ))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(super) fn restart_platform(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    start(paths, program)
}

#[allow(
    clippy::disallowed_methods,
    reason = "watches the host's own socket folder under ~/.misty/shared/host, which no grant covers"
)]
pub(super) fn socket_appears(
    socket: &Path,
) -> impl std::future::Future<Output = ()> + Send + 'static {
    use notify::{RecursiveMode, Watcher};
    let (appeared, wait) = tokio::sync::oneshot::channel::<()>();
    let socket: PathBuf = socket.to_path_buf();
    let folder = socket.parent().map(Path::to_path_buf);
    let appeared = Mutex::new(Some(appeared));
    let target = socket.clone();
    let watcher = folder.and_then(|folder| {
        let _ = std::fs::create_dir_all(&folder);
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if event.is_ok_and(|event| {
                    event.kind.is_create()
                        && event
                            .paths
                            .iter()
                            .any(|path| path.file_name() == target.file_name())
                }) {
                    if let Some(appeared) = appeared
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take()
                    {
                        let _ = appeared.send(());
                    }
                }
            })
            .ok()?;
        watcher.watch(&folder, RecursiveMode::NonRecursive).ok()?;
        Some(watcher)
    });
    async move {
        let _watcher = watcher;
        let _ = wait.await;
    }
}
