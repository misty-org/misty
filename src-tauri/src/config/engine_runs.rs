use serde::Serialize;
use std::time::Duration;

use super::cli_lifecycle::{command_for_binary, engine_bin, run_capture_capped, ProcOutput};

const CONNECTORS_LIMIT: Duration = Duration::from_secs(90);
const OUTPUT_LIMIT: usize = 64 << 20;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Connector {
    pub engine: String,
    pub name: String,
    pub origin: String,
    pub state: String,
}

fn engine_command(engine: &str) -> tokio::process::Command {
    let mut command = command_for_binary(&engine_bin(engine));
    let codex_home = (crate::config::host::host().codex_home)();
    if engine == "codex" && ::files::fs::exists(&codex_home) {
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
        _ => "The engine",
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

fn readable(name: &str) -> String {
    let spaced = name.replace(['-', '_'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn claude_connectors(output: &str) -> Vec<Connector> {
    output
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(": ")?;
            let (_, state) = rest.rsplit_once(" - ")?;
            let state = state.trim();
            let state = if state.contains("Connected") {
                "connected"
            } else if state.contains("authentication") {
                "needs_sign_in"
            } else if state.contains("Pending") {
                "pending"
            } else if state.contains("Failed") {
                "failed"
            } else {
                "off"
            };
            let (origin, name) = if let Some(app) = name.strip_prefix("claude.ai ") {
                ("account", app.to_string())
            } else if let Some(rest) = name.strip_prefix("plugin:") {
                let server = rest.rsplit(':').next().unwrap_or(rest);
                ("plugin", readable(server))
            } else {
                ("config", name.to_string())
            };
            Some(Connector {
                engine: "claude".into(),
                name,
                origin: origin.into(),
                state: state.into(),
            })
        })
        .collect()
}

pub async fn claude_account_connectors() -> Result<Vec<Connector>, String> {
    let output = run_ok("claude", &["mcp", "list"], CONNECTORS_LIMIT).await?;
    Ok(claude_connectors(&output)
        .into_iter()
        .filter(|connector| connector.origin == "account")
        .collect())
}

#[cfg(test)]
#[path = "engine_runs_tests.rs"]
mod tests;
