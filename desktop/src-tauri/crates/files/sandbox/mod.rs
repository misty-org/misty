#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub mod seatbelt;

pub mod command_lock;
pub mod linux_command_lock;
pub mod macos_command_lock;
pub mod windows_command_lock;

pub use command_lock::{
    detect_cannot_run_here, detect_platform, detect_runtime_cannot_run_here, run_locked_command,
    CommandLockConfig, CommandLockPlatform, CommandLockResult,
};
