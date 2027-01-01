use std::{ffi::OsString, path::PathBuf};

use anyhow::Result;
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};

use crate::{checks, config::Settings, desktop, environment, mobile, release, server, website};

mod args;
mod dispatch;
mod doctor;
mod server_args;
#[cfg(test)]
mod tests;

use args::*;
pub use args::{read, Cli};
pub use dispatch::dispatch;
pub(crate) use dispatch::open_dashboard;
use doctor::*;
use server_args::*;
