#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
mod cross_os;
#[cfg(not(target_os = "macos"))]
pub use cross_os::*;
