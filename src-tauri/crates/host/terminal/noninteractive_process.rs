// Copied from Herdr (https://github.com/herdrdev/herdr, src/noninteractive_process.rs, commit fc0f99a5),
// licensed under the Apache License, Version 2.0. Changed by Misty: its module paths, which sit under the host's
// herdr module, and every `git` it starts runs with hooks, fsmonitor and the system config turned off. See NOTICE.

use std::{ffi::OsStr, process::Command};

#[cfg(windows)]
const NULL_DEVICE: &str = "NUL";
#[cfg(not(windows))]
const NULL_DEVICE: &str = "/dev/null";

/// Builds a subprocess whose stdio is controlled by the caller and which never opens a Windows console.
pub(crate) fn command(program: impl AsRef<OsStr>) -> Command {
    let git = program.as_ref() == OsStr::new("git");
    let mut command = Command::new(program);
    crate::terminal::platform::configure_background_command(&mut command);
    if git {
        harden_git(&mut command);
    }
    command
}

pub(crate) fn harden_git(command: &mut Command) {
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_CONFIG_COUNT")
        .args([
            "-c",
            &format!("core.hooksPath={NULL_DEVICE}"),
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.file.allow=user",
        ]);
}

pub(crate) fn curl_command() -> Command {
    command("curl")
}
