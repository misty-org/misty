//! `misty` typed by an agent. In an agent's chat the commands that use Misty (open a page, make a task) belong to the
//! app that runs the chat. They go to the app's own `misty`, and the ones here keep working beside them, so an agent
//! has one command for both.

use std::ffi::{OsStr, OsString};
use std::process::Command;

use clap::CommandFactory;

/// Where the app's own `misty` is. Misty sets it in the chats of its agents.
const APP_COMMAND: &str = "MISTY_APP_COMMAND";
/// Set on what one `misty` hands to the other, so it is never handed back.
const PASSED_ON: &str = "MISTY_PASSED_ON";

/// Runs what belongs to the app there, and gives its exit code. None for everything else.
pub fn pass_on(arguments: Vec<OsString>) -> Option<i32> {
    let app = std::env::var_os(APP_COMMAND).filter(|path| !path.is_empty())?;
    if std::env::var_os(PASSED_ON).is_some() || is_ours(&arguments) {
        return None;
    }
    let mut command = Command::new(&app);
    command.args(arguments).env(PASSED_ON, "1");
    #[cfg(unix)]
    let failed = std::os::unix::process::CommandExt::exec(&mut command);
    #[cfg(not(unix))]
    let failed = match command.status() {
        Ok(status) => return Some(status.code().unwrap_or(1)),
        Err(error) => error,
    };
    eprintln!("misty: couldn't start {}: {failed}", app.to_string_lossy());
    Some(1)
}

fn is_ours(arguments: &[OsString]) -> bool {
    let Some(first) = arguments.first().and_then(|first| first.to_str()) else {
        return false;
    };
    // `misty build` builds the app, and `misty build list-threads` is about its Build page.
    if first == "build" {
        return arguments.get(1).is_none_or(|next| is_flag(next));
    }
    if is_flag(OsStr::new(first)) {
        return !matches!(first, "--help" | "-h");
    }
    first != "help"
        && (crate::cli::Cli::command().find_subcommand(first).is_some()
            || crate::extension::find(first).is_some())
}

fn is_flag(word: &OsStr) -> bool {
    word.to_str().is_some_and(|word| word.starts_with('-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ours(line: &str) -> bool {
        is_ours(
            &line
                .split_whitespace()
                .map(OsString::from)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn an_agent_gets_both_commands_under_one_name() {
        for line in [
            "doctor",
            "server logs",
            "build",
            "build --help",
            "terminal list",
            "--workspace x doctor",
        ] {
            assert!(ours(line), "{line}");
        }
        for line in [
            "",
            "help",
            "--help",
            "open example.com",
            "tasks",
            "build list-threads",
        ] {
            assert!(!ours(line), "{line}");
        }
    }
}
