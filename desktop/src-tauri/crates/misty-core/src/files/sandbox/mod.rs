#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub mod seatbelt;

#[cfg(unix)]
mod captured;
#[cfg(unix)]
mod chase;
pub mod command_lock;
#[cfg(unix)]
mod doorway;
pub mod linux_command_lock;
#[cfg(target_os = "linux")]
mod linux_network;
pub mod macos_command_lock;
#[cfg(target_os = "macos")]
mod macos_marks;
pub mod toolchains;
pub mod windows_command_lock;

/// Ends what the commands of a Misty that crashed left running. Call it before the first command.
pub fn end_left_behind() {
    #[cfg(target_os = "macos")]
    macos_marks::end_left_behind();
}

#[cfg(unix)]
pub use doorway::{never_for_bots, BotDoor, RefusedRequest};

pub use command_lock::{
    detect_cannot_run_here, detect_platform, detect_runtime_cannot_run_here, run_locked_command,
    run_locked_talk, CommandLockConfig, CommandLockPlatform, CommandLockResult, Talk,
};
