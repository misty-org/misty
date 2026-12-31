//! Cline.

use serde_json::{json, Value};

use crate::engine::providers::acp::agent::{set, Agent, Env};

/// One tool of Cline's runs several commands or files at once, and answers for each of them.
fn answers(output: &Value) -> Option<Vec<Value>> {
    let all: Vec<Value> = match output {
        // An old chat holds them as text, one in each line.
        Value::String(lines) => lines
            .lines()
            .map(|line| serde_json::from_str(line).ok())
            .collect::<Option<_>>()?,
        Value::Array(all) => all.clone(),
        Value::Object(_) => vec![output.clone()],
        _ => return None,
    };
    let known = !all.is_empty() && all.iter().all(|one| one["result"].is_string());
    known.then_some(all)
}

/// Several commands of one call are one command over several lines.
fn one_command(update: &mut Value) {
    let commands: Option<Vec<&str>> = update["rawInput"]["commands"]
        .as_array()
        .filter(|commands| !commands.is_empty())
        .and_then(|commands| commands.iter().map(Value::as_str).collect());
    if let Some(commands) = commands {
        update["rawInput"] = json!({ "command": commands.join("\n") });
    }
}

fn tidy(update: &mut Value) {
    let name = update["title"]
        .as_str()
        .and_then(|title| title.split(": ").next())
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.contains(char::is_whitespace))
        .map(str::to_owned);
    if let Some(name) = name {
        update["name"] = json!(name);
    }
    one_command(update);
    let Some(answers) = answers(&update["rawOutput"]) else {
        return;
    };
    let (mut code, mut words) = (None::<i64>, Vec::new());
    for answer in &answers {
        let mut said = answer["result"].as_str().unwrap_or_default();
        let (first, rest) = said.split_once('\n').unwrap_or((said, ""));
        let exit = first
            .strip_prefix("[Command exited with code ")
            .and_then(|told| told.strip_suffix(']')?.parse().ok());
        if let Some(exit) = exit {
            code = code.filter(|code| *code != 0).or(Some(exit));
            said = rest;
        }
        let said = Some(said).filter(|said| !said.is_empty());
        words.extend(said.or_else(|| answer["error"].as_str()));
    }
    update["rawOutput"] = json!({ "stdout": words.join("\n"), "exitCode": code });
    // It says that all of them are done even when one failed.
    if update["status"] == "completed" && answers.iter().any(|one| one["success"] == false) {
        update["status"] = json!("failed");
    }
}

pub struct Cline;

impl Agent for Cline {
    fn id(&self) -> &'static str {
        "cline"
    }
    fn name(&self) -> &'static str {
        "Cline"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp"]
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    fn name_command(&self, call: &mut Value) {
        one_command(call);
    }
    fn asking_args(&self, asks: bool) -> &'static [&'static str] {
        if asks {
            &["--auto-approve", "false"]
        } else {
            &["--auto-approve", "true"]
        }
    }
    fn asking_env(&self, _asks: bool, env: &mut Env) {
        // Otherwise its sessions move to a shared background process with someone else's environment.
        set(env, "CLINE_SESSION_BACKEND_MODE", "local");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_commands_are_one_row_with_the_first_bad_exit_code() {
        let mut update = json!({ "title": "run_commands: ls", "status": "completed",
            "rawInput": { "commands": ["ls", "false"] },
            "rawOutput": [
                { "result": "a", "success": true },
                { "result": "[Command exited with code 1]\nno", "success": false },
            ] });
        tidy(&mut update);
        assert_eq!(update["name"], "run_commands");
        assert_eq!(update["rawInput"]["command"], "ls\nfalse");
        assert_eq!(
            update["rawOutput"],
            json!({ "stdout": "a\nno", "exitCode": 1 })
        );
        assert_eq!(update["status"], "failed");
    }
}
