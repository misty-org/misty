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
mod zig;

use std::ffi::OsString;

use anyhow::Result;

use route::Place;

/// Runs `misty` with this program's arguments, and gives its exit code.
pub fn main() -> i32 {
    run(std::env::args_os().skip(1).collect(), computer::hand_on)
}

/// Runs `misty` with these words. `computer` carries out the commands about this computer.
pub fn run(words: Vec<OsString>, computer: fn(&[OsString]) -> i32) -> i32 {
    match route::place_of(&words, app::in_chat()) {
        Place::App if app::in_chat() => app::run(&words),
        // The person's own commands go through Misty's program too, which the app can tell from others.
        Place::App => computer(&words),
        Place::Computer => computer(&words),
        Place::Dev => extension::finish(here("misty dev", &words[1..])),
        Place::Here => extension::finish(here("misty", &words)),
        Place::Help => {
            println!("{}", route::HELP);
            0
        }
        Place::Version => {
            println!("misty {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Place::NeedsDev => {
            let words: Vec<_> = words.iter().map(|word| word.to_string_lossy()).collect();
            eprintln!(
                "misty: work on Misty's own code is under `misty dev`. Run: misty dev {}",
                words.join(" ")
            );
            2
        }
    }
}

/// The first words that mean something without the app, for who completes what is typed.
pub fn words() -> impl Iterator<Item = &'static str> {
    route::words()
}

fn here(called: &'static str, words: &[OsString]) -> Result<()> {
    let arguments = cli::read(called, words);
    misty_conf::apply_defaults("cli");
    misty_conf::point_server_env_dir();
    let settings = config::Settings::load(arguments.workspace.as_deref())?;
    cli::dispatch(arguments, settings)
}
