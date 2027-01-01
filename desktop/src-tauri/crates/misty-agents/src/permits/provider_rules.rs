//! The rules a person set in an agent's own program. That program holds its own agents to them, in Misty as anywhere else,
//! and they are changed there. They are read here only to be shown next to the permit.

use std::io;

use misty_core::files::fs;
use serde::Serialize;
use serde_json::Value;

use super::Answer;
use crate::starts::config::support::{claude_home, codex_home};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderRule {
    /// The agent's program, such as `claude`.
    pub provider: &'static str,
    /// As the program writes it, such as `Bash(git push *)`.
    pub rule: String,
    pub answer: Answer,
}

/// Every rule of each program that has such rules. One that can't be read is an error, not an empty list.
pub fn all() -> io::Result<Vec<ProviderRule>> {
    let mut rules = match fs::read_to_string(claude_home().join("settings.json")) {
        Ok(text) => of_claude(&text)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    let folder = match fs::read_dir(codex_home().join("rules")) {
        Ok(folder) => folder,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(rules),
        Err(error) => return Err(error),
    };
    let mut files: Vec<_> = folder
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|end| end == "rules"))
        .collect();
    files.sort();
    for file in files {
        rules.extend(of_codex(&fs::read_to_string(file)?));
    }
    Ok(rules)
}

fn of_claude(text: &str) -> io::Result<Vec<ProviderRule>> {
    let settings: Value = serde_json::from_str(text)?;
    let lists = [
        ("deny", Answer::No),
        ("ask", Answer::Ask),
        ("allow", Answer::Yes),
    ];
    Ok(lists
        .into_iter()
        .flat_map(|(list, answer)| {
            let rules = settings["permissions"][list].as_array();
            rules
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(move |rule| ProviderRule {
                    provider: "claude",
                    rule: rule.to_owned(),
                    answer,
                })
                .collect::<Vec<_>>()
        })
        .collect())
}

/// Reads each `prefix_rule(pattern = ["git", "push"], decision = "prompt")`.
fn of_codex(text: &str) -> Vec<ProviderRule> {
    let code: String = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    code.split("prefix_rule(")
        .skip(1)
        .filter_map(|call| {
            let pattern = list_after(call, "pattern")?;
            let decision = call
                .split_once("decision")
                .and_then(|(_, rest)| rest.split('"').nth(1));
            Some(ProviderRule {
                provider: "codex",
                rule: pattern,
                answer: match decision {
                    Some("forbidden") => Answer::No,
                    Some("prompt") => Answer::Ask,
                    _ => Answer::Yes,
                },
            })
        })
        .collect()
}

/// The words of a list, where a word can itself be a list of choices: `["gh", ["pr", "issue"]]` is `gh pr|issue`.
fn list_after(call: &str, name: &str) -> Option<String> {
    let list = call.split_once(name)?.1.split_once('[')?.1;
    let (mut words, mut depth, mut word) = (String::new(), 1, None::<String>);
    for at in list.chars() {
        match (&mut word, at) {
            (Some(text), '"') => {
                words.push_str(text);
                word = None;
            }
            (Some(text), at) => text.push(at),
            (None, '"') => word = Some(String::new()),
            (None, '[') => depth += 1,
            (None, ']') => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            (None, ',') => words.push(if depth == 1 { ' ' } else { '|' }),
            (None, _) => {}
        }
    }
    let words = words.trim_matches([' ', '|']).to_owned();
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_rules_are_read_from_its_settings() {
        let rules =
            of_claude(r#"{"permissions":{"allow":["Read"],"deny":["Bash(rm *)"]},"model":"x"}"#)
                .unwrap();
        let said: Vec<_> = rules.iter().map(|one| (&*one.rule, one.answer)).collect();
        assert_eq!(said, [("Bash(rm *)", Answer::No), ("Read", Answer::Yes)]);
        assert!(of_claude("{}").unwrap().is_empty());
        assert!(of_claude("not json").is_err());
    }

    #[test]
    fn codex_rules_are_read_from_its_files() {
        let rules = of_codex(
            "# prefix_rule(pattern = [\"no\"])\nprefix_rule(\n  pattern = [\"git\", \"push\"],\n  decision = \"prompt\",\n)\n\
             prefix_rule(pattern=[\"gh\", [\"pr\", \"issue\"]], decision=\"forbidden\")\nprefix_rule(pattern=[\"ls\"])",
        );
        let said: Vec<_> = rules.iter().map(|one| (&*one.rule, one.answer)).collect();
        assert_eq!(
            said,
            [
                ("git push", Answer::Ask),
                ("gh pr|issue", Answer::No),
                ("ls", Answer::Yes)
            ]
        );
    }
}
