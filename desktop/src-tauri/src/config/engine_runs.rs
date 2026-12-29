use std::time::Duration;

use super::cli_lifecycle::{command_for_binary, engine_bin, run_capture_capped, ProcOutput};

const OUTPUT_LIMIT: usize = 64 << 20;

fn engine_command(engine: &str) -> tokio::process::Command {
    let mut command = command_for_binary(&engine_bin(engine));
    let codex_home = (crate::config::host::host().codex_home)();
    if engine == "codex" && misty_core::files::fs::exists(&codex_home) {
        command.env("CODEX_HOME", codex_home);
    }
    command
}

async fn run(engine: &str, args: &[&str], limit: Duration) -> Result<ProcOutput, String> {
    let mut command = engine_command(engine);
    command.args(args);
    let output = run_capture_capped(&mut command, limit, OUTPUT_LIMIT).await?;
    if output.timed_out {
        return Err(format!("{} didn't answer in time.", engine_label(engine)));
    }
    if output.stdout.len() > OUTPUT_LIMIT {
        return Err(format!(
            "{} listed more than Misty can read.",
            engine_label(engine)
        ));
    }
    Ok(output)
}

pub async fn run_ok(engine: &str, args: &[&str], limit: Duration) -> Result<String, String> {
    let output = run(engine, args, limit).await?;
    if output.status.is_some_and(|status| status.success()) {
        Ok(output.stdout)
    } else {
        Err(failure_text(engine, &output))
    }
}

fn engine_label(engine: &str) -> &'static str {
    match engine {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "grok" => "Grok",
        "gemini" => "Gemini CLI",
        "agy" => "Antigravity",
        "opencode" => "OpenCode",
        "cursor" => "Cursor",
        "kiro" => "Kiro",
        "pi" => "Pi",
        "muse" => "Muse",
        "fx" => "fx",
        other => misty_agents::engine::EngineKind::from_id(other)
            .map_or("The engine", misty_agents::engine::EngineKind::display_name),
    }
}

fn last_json_line(output: &str) -> Option<serde_json::Value> {
    output
        .lines()
        .rev()
        .map(str::trim)
        .filter(|line| line.starts_with('{'))
        .find_map(|line| serde_json::from_str(line).ok())
}

fn failure_text(engine: &str, output: &ProcOutput) -> String {
    let said = format!("{}\n{}", output.stdout, output.stderr);
    if said
        .lines()
        .any(|line| line.trim().ends_with("AUTH_REQUIRED"))
    {
        return format!("Sign in to {} first.", engine_label(engine));
    }
    let from_json = last_json_line(&output.stdout).and_then(|result| {
        ["error", "message"]
            .iter()
            .find_map(|key| result[key].as_str().map(str::to_string))
    });
    from_json
        .or_else(|| {
            output
                .stderr
                .lines()
                .rev()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("{} couldn't do this.", engine_label(engine)))
}

#[cfg(test)]
#[path = "engine_runs_tests.rs"]
mod tests;
