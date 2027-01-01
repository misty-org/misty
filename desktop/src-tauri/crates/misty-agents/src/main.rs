#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

#[cfg(target_os = "linux")]
mod confine;
mod env;
mod worker;

use std::ffi::OsString;

const USAGE_ERROR: i32 = 2;

fn main() {
    let args: Vec<OsString> = std::env::args_os().collect();
    let name = misty_core::shell::called_as(args.first().map(OsString::as_os_str));
    let code = if args.get(1).is_some_and(|mode| mode == "guard-hook") {
        // An agent's CLI starts this before each step, by the name this program happens to have.
        misty_agents::engine::guard::link::hook(&args[2..])
    } else if name == "misty" {
        if args.get(1).and_then(|mode| mode.to_str()) == Some("host") {
            misty_agents::host::run(&args[2..])
        } else {
            misty_agents::host::api::cli(&args[1..])
        }
    } else {
        match args.get(1).and_then(|mode| mode.to_str()) {
            Some("worker") => worker::run(),
            Some("env") => env::run(&args[2..]),
            Some("host") => misty_agents::host::run(&args[2..]),
            Some("api") => misty_agents::host::api::cli(&args[2..]),
            _ => {
                eprintln!(
                    "misty-agents: run as `misty-agents worker`, `misty-agents env`, `misty-agents host` or `misty-agents api`"
                );
                USAGE_ERROR
            }
        }
    };
    std::process::exit(code);
}
