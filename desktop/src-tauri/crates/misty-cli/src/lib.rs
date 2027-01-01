//! The `misty` command, and what programs that add commands to it build on (`extension`).

mod artifacts;
mod checks;
#[cfg(test)]
mod checks_tests;
mod cli;
mod cloudflare;
mod config;
mod desktop;
mod diagnostics;
mod environment;
pub mod extension;
mod guide;
mod hooks;
mod in_chat;
mod misty_conf;
mod mobile;
mod process;
mod release;
mod server;
mod setup;
mod sign_in;
mod terminal;
#[cfg(test)]
mod test_support;
mod website;
mod workspace;
mod zig;

use anyhow::Result;
use clap::Parser;

/// Runs `misty` with this program's arguments, and gives its exit code.
pub fn main() -> i32 {
    if let Some(code) = in_chat::pass_on(std::env::args_os().skip(1).collect()) {
        return code;
    }
    extension::finish(run())
}

fn run() -> Result<()> {
    misty_conf::apply_defaults("cli");
    misty_conf::point_server_env_dir();
    let arguments = cli::Cli::parse();
    let settings = config::Settings::load(arguments.workspace.as_deref())?;
    cli::dispatch(arguments, settings)
}
