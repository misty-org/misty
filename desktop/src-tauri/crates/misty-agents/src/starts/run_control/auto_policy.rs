//! Plain-language approval policies (personal + per-repository `.misty/auto-policy.md`) and
//! Auto (judge) mode configuration.
//!
//! Merge semantics enforce stricter-wins:
//! - Hardcoded guardrails always apply first and cannot be overridden.
//! - Repository `.misty/auto-policy.md` can ONLY add restrictions (`Never allow` and `Ask first`).
//! - Repository `Always allow` entries are ignored for safety and never loosen personal rules.

use misty_core::storage::store::Store;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_POLICY_BYTES: usize = 64 * 1024;

pub const MAX_RULES_PER_SECTION: usize = 200;

pub const MAX_RULE_CHARS: usize = 400;

pub const MAX_FREEFORM_CHARS: usize = 8_000;

pub const DEFAULT_TIMEOUT_MS: u64 = 12_000;

pub const MIN_TIMEOUT_MS: u64 = 2_000;

pub const MAX_TIMEOUT_MS: u64 = 60_000;

pub fn ensure_schema(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS auto_policy_state (
            account TEXT PRIMARY KEY,
            judge_config_json TEXT NOT NULL,
            policy_markdown TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );",
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeReviewer {
    #[default]
    MistyJudge,
    ClaudeClassifier,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoJudgeConfig {
    pub enabled: bool,
    pub claude_reviewer: ClaudeReviewer,
    /// `"automatic"` or a local CLI engine id (`"claude"`, `"codex"`, `"gemini"`).
    pub judge_provider: String,
    /// Optional explicit model ID for the judge CLI. Empty uses the CLI's default model.
    pub judge_model: String,
    /// Maximum duration to wait for a judge verdict before failing closed to Ask first.
    pub timeout_ms: u64,
}

impl Default for AutoJudgeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            claude_reviewer: ClaudeReviewer::MistyJudge,
            judge_provider: "automatic".to_owned(),
            judge_model: String::new(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
        }
    }
}

impl AutoJudgeConfig {
    pub fn sanitized(mut self) -> Result<Self, String> {
        self.timeout_ms = self.timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
        self.judge_provider = self.judge_provider.trim().to_ascii_lowercase();
        if self.judge_provider.is_empty() {
            self.judge_provider = "automatic".to_owned();
        }
        validate_identifier(&self.judge_provider, "judge provider", 64)?;
        self.judge_model = self.judge_model.trim().to_owned();
        if !self.judge_model.is_empty() {
            validate_model_id(&self.judge_model)?;
        }
        Ok(self)
    }
}

pub fn validate_identifier(value: &str, label: &str, max_len: usize) -> Result<(), String> {
    if value.len() > max_len
        || value.starts_with('-')
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!("Invalid {label}."));
    }
    Ok(())
}

pub fn validate_model_id(value: &str) -> Result<(), String> {
    if value.len() > 128
        || value.starts_with('-')
        || !value.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '+' | '~' | '-')
        })
    {
        return Err("Invalid judge model ID.".to_owned());
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoPolicyDocument {
    pub environment: String,
    pub always_allow: Vec<String>,
    pub ask_first: Vec<String>,
    pub never_allow: Vec<String>,
    pub notes: String,
}

pub fn clean_freeform(text: &str) -> String {
    let cleaned: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .take(MAX_FREEFORM_CHARS)
        .collect();
    cleaned.trim().to_owned()
}

pub fn clean_rule_line(line: &str) -> Option<String> {
    let mut trimmed = line.trim();
    for prefix in ["- ", "* ", "• ", "– ", "— "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            trimmed = rest.trim();
            break;
        }
    }
    if trimmed.is_empty() || trimmed.starts_with("<!--") {
        return None;
    }
    let cleaned: String = trimmed
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_RULE_CHARS)
        .collect();
    let cleaned = cleaned.trim().to_owned();
    (!cleaned.is_empty()).then_some(cleaned)
}

pub fn dedup_rules(rules: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in rules {
        if out.len() >= MAX_RULES_PER_SECTION {
            break;
        }
        let Some(rule) = clean_rule_line(&raw) else {
            continue;
        };
        let key = rule.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(rule);
        }
    }
    out
}

impl AutoPolicyDocument {
    pub fn sanitized(self) -> Self {
        Self {
            environment: clean_freeform(&self.environment),
            always_allow: dedup_rules(self.always_allow),
            ask_first: dedup_rules(self.ask_first),
            never_allow: dedup_rules(self.never_allow),
            notes: clean_freeform(&self.notes),
        }
    }

    pub fn parse_markdown(markdown: &str) -> Self {
        #[derive(Clone, Copy)]
        enum Section {
            None,
            Environment,
            AlwaysAllow,
            AskFirst,
            NeverAllow,
            Notes,
        }

        let bounded: String = markdown.chars().take(MAX_POLICY_BYTES).collect();
        let mut section = Section::None;
        let mut environment_lines: Vec<&str> = Vec::new();
        let mut always_allow: Vec<String> = Vec::new();
        let mut ask_first: Vec<String> = Vec::new();
        let mut never_allow: Vec<String> = Vec::new();
        let mut notes_lines: Vec<&str> = Vec::new();

        let normalized_input = bounded.replace("\r\n", "\n");
        for raw_line in normalized_input.lines() {
            let trimmed = raw_line.trim();
            if let Some(heading) = trimmed
                .strip_prefix("## ")
                .or_else(|| trimmed.strip_prefix("### "))
            {
                let normalized = heading.trim().to_ascii_lowercase();
                section = match normalized.as_str() {
                    "environment" | "workspace" | "trusted environment" => Section::Environment,
                    "always allow" | "allow" | "auto allow" => Section::AlwaysAllow,
                    "ask first" | "ask" | "require approval" => Section::AskFirst,
                    "never allow" | "never" | "deny" | "blocked" => Section::NeverAllow,
                    "notes" | "guidance" | "additional notes" => Section::Notes,
                    _ => Section::None,
                };
                continue;
            }
            if trimmed.starts_with("# ") {
                continue;
            }
            match section {
                Section::None => {}
                Section::Environment => environment_lines.push(raw_line),
                Section::AlwaysAllow => {
                    if let Some(rule) = clean_rule_line(raw_line) {
                        always_allow.push(rule);
                    }
                }
                Section::AskFirst => {
                    if let Some(rule) = clean_rule_line(raw_line) {
                        ask_first.push(rule);
                    }
                }
                Section::NeverAllow => {
                    if let Some(rule) = clean_rule_line(raw_line) {
                        never_allow.push(rule);
                    }
                }
                Section::Notes => notes_lines.push(raw_line),
            }
        }

        Self {
            environment: environment_lines.join("\n"),
            always_allow,
            ask_first,
            never_allow,
            notes: notes_lines.join("\n"),
        }
        .sanitized()
    }

    pub fn to_markdown(&self) -> String {
        let doc = self.clone().sanitized();
        let mut out = String::from("# Auto approval policy\n");

        out.push_str("\n## Environment\n");
        if !doc.environment.is_empty() {
            out.push_str(&doc.environment);
            out.push('\n');
        }

        out.push_str("\n## Always allow\n");
        for rule in &doc.always_allow {
            out.push_str("- ");
            out.push_str(rule);
            out.push('\n');
        }

        out.push_str("\n## Ask first\n");
        for rule in &doc.ask_first {
            out.push_str("- ");
            out.push_str(rule);
            out.push('\n');
        }

        out.push_str("\n## Never allow\n");
        for rule in &doc.never_allow {
            out.push_str("- ");
            out.push_str(rule);
            out.push('\n');
        }

        out.push_str("\n## Notes\n");
        if !doc.notes.is_empty() {
            out.push_str(&doc.notes);
            out.push('\n');
        }

        out
    }
}

pub fn load_config_and_personal(
    store: &Store,
    account: &str,
) -> (AutoJudgeConfig, AutoPolicyDocument) {
    let read = || -> rusqlite::Result<Option<(String, String)>> {
        let conn = store.connect()?;
        ensure_schema(&conn)?;
        conn.query_row(
            "SELECT judge_config_json, policy_markdown FROM auto_policy_state WHERE account = ?1",
            [account],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
    };
    if let Ok(Some((cfg_json, md))) = read() {
        let config = serde_json::from_str::<AutoJudgeConfig>(&cfg_json)
            .ok()
            .and_then(|c| c.sanitized().ok())
            .unwrap_or_default();
        let doc = AutoPolicyDocument::parse_markdown(&md);
        return (config, doc);
    }
    (AutoJudgeConfig::default(), AutoPolicyDocument::default())
}
