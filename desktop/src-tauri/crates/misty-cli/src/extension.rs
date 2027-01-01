//! Commands that live in programs of their own. `misty dev <name>` runs `misty-<name>` when it is installed, so a
//! command that only some people need stays with what it is for. `misty cloud` works without `dev` too.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{bail, Context, Result};

pub use crate::environment::apply as apply_environment;
pub use crate::hooks::{toplevel, verify_server_commit};
pub use crate::misty_conf::{apply_defaults, data_folder};
pub use crate::process::CommandSpec;
pub use crate::workspace::Workspace;

/// The checkouts, for an extension as it starts.
pub fn workspace() -> Result<Workspace> {
    crate::misty_conf::apply_defaults("cli");
    crate::misty_conf::point_server_env_dir();
    Ok(crate::config::Settings::load(None)?.workspace)
}

/// Says what went wrong, if anything did, and gives the exit code.
pub fn finish(result: Result<()>) -> i32 {
    let Err(error) = result else { return 0 };
    if let Some(crate::hooks::Failed(code)) = error.downcast_ref::<crate::hooks::Failed>() {
        return *code;
    }
    eprintln!("error: {error:#}");
    1
}

/// Where the program for `misty dev <name>` is, when there is one.
pub(crate) fn find(name: &str) -> Option<PathBuf> {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || name.starts_with('-') || !name.chars().all(plain) {
        return None;
    }
    let program = format!("misty-{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(&program))
        .find(|program| program.is_file())
}

/// Runs `misty dev <name> …`. Its exit code becomes this one's.
pub(crate) fn run(workspace: &Workspace, name: &str, arguments: &[OsString]) -> Result<()> {
    let Some(program) = find(name) else {
        bail!("There is no command {name}. Run misty dev --help to see them all.");
    };
    let status = Command::new(&program)
        .args(arguments)
        .env("MISTY_ROOT", &workspace.root)
        .status()
        .with_context(|| format!("could not start {}", program.display()))?;
    if !status.success() {
        return Err(crate::hooks::Failed(status.code().unwrap_or(1)).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_name_is_looked_for() {
        for name in ["", "-x", "../cloud", "a/b", "No", "no-such-extension"] {
            assert!(find(name).is_none(), "{name}");
        }
    }
}
