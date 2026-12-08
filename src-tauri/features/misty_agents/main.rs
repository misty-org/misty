#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

mod daemon;
mod env;
mod worker;

use std::ffi::OsString;

const USAGE_ERROR: i32 = 2;

fn main() {
    let args: Vec<OsString> = std::env::args_os().collect();
    let name = shell_worker::called_as(args.first().map(OsString::as_os_str));
    let code = if name == "misty-agents" {
        match args.get(1).and_then(|mode| mode.to_str()) {
            Some("worker") => worker::run(),
            Some("shell") => daemon::run(),
            Some("terminal") => shell_worker::terminal(),
            Some("env") => env::run(&args[2..]),
            _ => {
                eprintln!(
                    "misty-agents: run as `misty-agents worker`, `misty-agents shell`, `misty-agents terminal`, `misty-agents env` or as a tool"
                );
                USAGE_ERROR
            }
        }
    } else {
        shell_worker::run(&args)
    };
    std::process::exit(code);
}
