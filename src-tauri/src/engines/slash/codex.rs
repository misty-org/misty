use super::{turn, Command};

pub const COMMANDS: &[Command] = &[
    turn(
        "compact",
        "Summarize the conversation so far to free context",
    ),
    turn("review", "Review the current changes and find issues").hint("[instructions]"),
    turn(
        "init",
        "Create an AGENTS.md file with instructions for Codex",
    ),
];

