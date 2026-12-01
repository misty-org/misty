#[cfg(any(target_os = "macos", windows))]
mod host;
#[cfg(any(target_os = "macos", windows))]
pub use host::*;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
