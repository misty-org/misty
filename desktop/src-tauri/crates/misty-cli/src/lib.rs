//! The `misty` command, and what programs that add commands to it build on (`extension`).
//!
//! All of it is here. Misty's own program (misty-agents) carries this crate too and becomes `misty` when it is started by
//! that name, so the app, a server and a computer with Misty's code all have the same one.

mod app;
/// How a command reaches the app, for who asks it in another way than an agent in its chat.
pub mod from_app {
    pub use crate::app::{ask, print, typed_in, Trouble};
}
mod artifacts;
mod checks;
#[cfg(test)]
mod checks_tests;
mod cli;
mod cloudflare;
mod computer;
mod config;
mod desktop;
mod diagnostics;
mod environment;
pub mod extension;
mod guide;
mod hooks;
mod misty_conf;
mod mobile;
mod myself;
mod process;
mod release;
mod route;
mod server;
mod setup;
mod sign_in;
#[cfg(test)]
mod test_support;
mod website;
mod workspace;

use std::ffi::OsString;

use anyhow::Result;

use route::Place;

/// Runs `misty` with this program's arguments, and gives its exit code.
pub fn main() -> i32 {
    run(std::env::args_os().skip(1).collect(), computer::hand_on)
}

/// Runs `misty` with these words. `computer` carries out the commands about this computer.
pub fn run(words: Vec<OsString>, computer: fn(&[OsString]) -> i32) -> i32 {
    match route::place_of(&words, app::in_chat(), has_code()) {
        Place::App if app::in_chat() => app::run(&words),
        // The person's own commands go through Misty's program too, which the app can tell from others.
        Place::App => computer(&words),
        Place::Computer => computer(&words),
        Place::Here => extension::finish(here(route::without_lead(&words))),
        Place::Help => {
            println!("{}", route::help(has_code()));
            0
        }
        Place::Version => {
            println!("misty {}", env!("CARGO_PKG_VERSION"));
            0
        }
    }
}

/// The first words that mean something without the app, for who completes what is typed.
pub fn words() -> impl Iterator<Item = &'static str> {
    route::words(has_code())
}

/// Whether Misty's own code is on this computer: around the current folder, or where it usually is.
pub fn has_code() -> bool {
    config::Settings::load(None).is_ok_and(|settings| settings.workspace.has_app())
}

fn here(words: &[OsString]) -> Result<()> {
    let arguments = cli::read(words);
    misty_conf::apply_defaults("cli");
    misty_conf::point_server_env_dir();
    let settings = config::Settings::load(arguments.workspace.as_deref())?;
    cli::dispatch(arguments, settings)
}
