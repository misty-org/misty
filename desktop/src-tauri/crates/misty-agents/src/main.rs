#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

#[cfg(target_os = "linux")]
mod confine;
mod daemon;
mod env;
mod worker;

use std::ffi::OsString;

const USAGE_ERROR: i32 = 2;

fn main() {
    let args: Vec<OsString> = std::env::args_os().collect();
    let name = misty_core::shell::called_as(args.first().map(OsString::as_os_str));
    let code = if name == "misty-agents" {
        match args.get(1).and_then(|mode| mode.to_str()) {
            Some("worker") => worker::run(),
            Some("shell") => daemon::run(),
            Some("terminal") => misty_core::shell::terminal(),
            Some("script") => misty_core::shell::script_mode::run_here(),
            Some("env") => env::run(&args[2..]),
            Some("host") => misty_agents::host::run(&args[2..]),
            Some("api") => misty_agents::host::api::cli(&args[2..]),
            _ => {
                eprintln!(
                    "misty-agents: run as `misty-agents worker`, `misty-agents shell`, `misty-agents terminal`, `misty-agents env`, `misty-agents host`, `misty-agents api` or as a tool"
                );
                USAGE_ERROR
            }
        }
    } else if name == "misty" {
        misty_agents::host::api::cli(&args[1..])
    } else {
        misty_core::shell::run(&args)
    };
    std::process::exit(code);
}
