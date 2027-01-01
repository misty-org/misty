pub(crate) use misty_agents::starts::resolve::*;
use std::path::PathBuf;

pub fn find_program(name: &str) -> Option<PathBuf> {
    find_cli_binary(name, None)
}

#[cfg(not(target_os = "macos"))]
pub fn command_for(path: &std::path::Path) -> tokio::process::Command {
    command_for_binary(&path.to_string_lossy())
}

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;
