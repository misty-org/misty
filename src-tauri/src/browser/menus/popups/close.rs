use super::*;

#[cfg(windows)]
pub(in crate::browser) fn forget_close_handler(_id: &str) {}

#[cfg(target_os = "macos")]
use std::sync::OnceLock;
#[cfg(target_os = "macos")]
type CloseTarget = (AppHandle, String);
#[cfg(target_os = "macos")]
static CLOSE_TARGETS: OnceLock<Mutex<HashMap<usize, CloseTarget>>> = OnceLock::new();
#[cfg(target_os = "macos")]
fn close_targets() -> &'static Mutex<HashMap<usize, CloseTarget>> {
    CLOSE_TARGETS.get_or_init(Mutex::default)
}
#[cfg(target_os = "macos")]
pub(in crate::browser) fn forget_close_handler(id: &str) {
    if let Ok(mut targets) = close_targets().lock() {
        targets.retain(|_, (_, target)| target != id);
    }
}
