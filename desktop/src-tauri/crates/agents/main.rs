#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

#[cfg(target_os = "linux")]
mod confine;
mod daemon;
mod env;
mod linux_sandbox;
mod worker;

use std::ffi::OsString;

const USAGE_ERROR: i32 = 2;

fn main() {
    let args: Vec<OsString> = std::env::args_os().collect();
    let name = shell::called_as(args.first().map(OsString::as_os_str));
    let code = if name == "misty-agents" {
        match args.get(1).and_then(|mode| mode.to_str()) {
            Some("worker") => worker::run(),
            Some("shell") => daemon::run(),
            Some("terminal") => shell::terminal(),
            Some("env") => env::run(&args[2..]),
            Some("host") => host::run(&args[2..]),
            Some("api") => host::api::cli(&args[2..]),
            Some("command-lock") => linux_sandbox::run_cli(&args[2..]),
            _ => {
                eprintln!(
                    "misty-agents: run as `misty-agents worker`, `misty-agents shell`, `misty-agents terminal`, `misty-agents env`, `misty-agents host`, `misty-agents api`, `misty-agents command-lock` or as a tool"
                );
                USAGE_ERROR
            }
        }
    } else if name == "misty" {
        host::api::cli(&args[1..])
    } else {
        shell::run(&args)
    };
    std::process::exit(code);
}
