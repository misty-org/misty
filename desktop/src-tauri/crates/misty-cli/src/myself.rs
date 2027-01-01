//! How to start this same command again. It is a program called `misty`, or a part of Misty's own program, which
//! becomes it when its first word is `misty`.

use std::path::PathBuf;

use anyhow::{Context, Result};

pub(crate) const AS_MISTY: &str = "misty";

/// The program, and the words that go before a command's own.
pub(crate) fn program() -> Result<(PathBuf, &'static [&'static str])> {
    let program = std::env::current_exe().context("could not find the misty program")?;
    // A chat's own link to it goes away with the chat's folder.
    let program = std::fs::canonicalize(&program).unwrap_or(program);
    let shared = program
        .file_stem()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("misty-agents"));
    Ok((program, if shared { &[AS_MISTY] } else { &[] }))
}
