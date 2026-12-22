#[path = "snapshots.rs"]
pub mod snapshots;


#[cfg(target_os = "macos")]
use base64::Engine as _;
#[cfg(target_os = "macos")]
use serde_json::json;


#[cfg(test)]
mod tests {
}
