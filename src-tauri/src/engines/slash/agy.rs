use super::{turn, Command};

pub const COMMANDS: &[Command] = &[
    turn(
        "goal",
        "Keep working on its own until the objective is met, without stopping to confirm",
    )
    .hint("<objective>"),
    turn(
        "boost",
        "Multi-agent deep reasoning for hard bugs, race conditions and algorithms",
    )
    .hint("<task>"),
    turn(
        "teamwork",
        "An agent team for multi-day, repo-scale work such as migrations, after a scoping interview",
    )
    .hint("<objective>"),
    turn(
        "grill-me",
        "Interview you one question at a time to align on a plan",
    )
    .hint("<plan>"),
    turn(
        "run-workflow",
        "Write a reviewable Python script that runs many agents in parallel and in phases",
    )
    .hint("<task>"),
    turn(
        "swarm",
        "Named workers and a verifier split the task and coordinate on a shared board",
    )
    .hint("<task>"),
    turn(
        "learn",
        "Turn this session's corrections into lasting rules or skills, once you approve them",
    )
    .hint("<instruction>"),
    turn(
        "schedule",
        "Run an instruction once on a timer, or on a recurring cron schedule",
    )
    .hint("\"<cron>\" <instruction>"),
    turn(
        "browser",
        "Hand web testing, screenshots and console or network checks to a browser subagent",
    )
    .hint("<task>"),
    turn(
        "agy-customizations",
        "Create, fix or explain rules, skills, plugins, hooks and MCP servers",
    )
    .hint("<request>"),
    turn(
        "antigravity-guide",
        "Answer a question about using Antigravity from its documentation",
    )
    .hint("<question>"),
];

