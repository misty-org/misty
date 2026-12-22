use super::{turn, Command};

const GROK: &[Command] = &[
    turn(
        "compact",
        "Compress conversation history to save context window",
    ),
    turn("context", "Show context window usage and session stats"),
    turn(
        "session-info",
        "Show session details (model, turns, context usage)",
    ),
];

pub fn withheld(engine: &str) -> &'static [&'static str] {
    match engine {
        "grok" => &["always-approve"],
        _ => &[],
    }
}

pub fn commands(engine: &str) -> &'static [Command] {
    match engine {
        "grok" => GROK,
        _ => &[],
    }
}

