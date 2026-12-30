//! Matches what a run wants to do with the person's own rules, written in plain words.

use super::*;

pub(super) fn extract_quoted_segments(rule: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let chars: Vec<char> = rule.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let q = chars[i];
        if q == '`' || q == '"' || q == '\'' {
            let start = i + 1;
            let mut j = start;
            while j < chars.len() && chars[j] != q {
                j += 1;
            }
            if j < chars.len() && j > start {
                let seg: String = chars[start..j].iter().collect();
                let seg = seg.trim().to_owned();
                if seg.len() >= 2 {
                    segments.push(seg);
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    segments
}

pub(super) fn glob_matches(pattern: &str, candidate: &str) -> bool {
    let pat = pattern.to_ascii_lowercase();
    let text = candidate.to_ascii_lowercase();
    if !pat.contains('*') {
        return text.contains(&pat);
    }
    let parts: Vec<&str> = pat.split('*').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return false;
    }
    let mut cursor = 0;
    for part in parts {
        let Some(pos) = text[cursor..].find(part) else {
            return false;
        };
        cursor += pos + part.len();
    }
    true
}

pub(super) fn extract_repo_scope(rule: &str) -> Option<String> {
    static REPO_SCOPE_RE: OnceLock<Regex> = OnceLock::new();
    let re = REPO_SCOPE_RE.get_or_init(|| {
        Regex::new(r"(?i)\bin\s+(?:the\s+)?(?:repo(?:sitory)?|folder|project)\s+([a-z0-9._-]+)\b")
            .expect("fixed repo scope regex")
    });
    re.captures(rule)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_ascii_lowercase())
}

pub(super) fn strip_repo_scope_clause(rule: &str) -> String {
    static REPO_SCOPE_RE: OnceLock<Regex> = OnceLock::new();
    let re = REPO_SCOPE_RE.get_or_init(|| {
        Regex::new(r"(?i)\bin\s+(?:the\s+)?(?:repo(?:sitory)?|folder|project)\s+[a-z0-9._-]+\b")
            .expect("fixed repo scope regex")
    });
    re.replace_all(rule, "").into_owned()
}

pub(super) fn folder_matches_scope(folder: &str, scope: &str) -> bool {
    if folder.trim().is_empty() {
        return false;
    }
    let basename = Path::new(folder)
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    basename == scope || folder.to_ascii_lowercase().ends_with(&format!("/{scope}"))
}

pub(super) fn meaningful_tokens(text: &str) -> Vec<String> {
    const STOP_WORDS: &[&str] = &[
        "allow",
        "always",
        "never",
        "ask",
        "first",
        "before",
        "after",
        "run",
        "running",
        "execute",
        "executing",
        "command",
        "commands",
        "tool",
        "tools",
        "action",
        "actions",
        "the",
        "this",
        "that",
        "for",
        "from",
        "with",
        "into",
        "onto",
        "any",
        "all",
        "and",
        "or",
        "not",
        "in",
        "on",
        "to",
        "of",
        "a",
        "an",
        "my",
        "our",
        "without",
        "asking",
        "approval",
        "please",
        "use",
        "using",
        "do",
        "don",
        "dont",
        "t",
    ];
    text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | '*')))
        .map(|tok| tok.trim_matches('.').to_ascii_lowercase())
        .filter(|tok| tok.len() >= 2 && !STOP_WORDS.contains(&tok.as_str()))
        .collect()
}

pub(super) fn rule_matches(
    rule: &str,
    tool: &str,
    summary: &str,
    folder: &str,
    touches: &[String],
) -> bool {
    if let Some(scope) = extract_repo_scope(rule) {
        if !folder_matches_scope(folder, &scope) {
            return false;
        }
    }
    let haystack = format!("{tool} {summary} {}", touches.join(" ")).to_ascii_lowercase();
    let quoted = extract_quoted_segments(rule);
    if !quoted.is_empty() {
        return quoted.iter().all(|seg| glob_matches(seg, &haystack));
    }
    let cleaned = strip_repo_scope_clause(rule);
    let tokens = meaningful_tokens(&cleaned);
    if tokens.is_empty() {
        return false;
    }
    let haystack_tokens: Vec<String> = haystack
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/')))
        .map(|tok| tok.trim_matches('.').to_owned())
        .filter(|tok| !tok.is_empty())
        .collect();

    tokens.iter().all(|tok| {
        if tok.contains('*') {
            glob_matches(tok, &haystack)
        } else {
            haystack_tokens.iter().any(|cand| cand == tok)
        }
    })
}

pub(super) fn has_shell_chaining(cmd: &str) -> bool {
    cmd.contains("&&")
        || cmd.contains("||")
        || cmd.contains(';')
        || cmd.contains('|')
        || cmd.contains("$(")
        || cmd.contains('`')
        || cmd.contains('\n')
        || cmd.contains('>')
}

/// Whether a rule itself allows a chained command. The backticks around a command in it are only quotes.
pub(super) fn rule_allows_chaining(rule: &str) -> bool {
    let quoted = extract_quoted_segments(rule);
    if quoted.is_empty() {
        has_shell_chaining(rule)
    } else {
        quoted.iter().any(|command| has_shell_chaining(command))
    }
}

pub(super) fn evaluate_compiled_rules(
    policy: &EffectiveAutoPolicy,
    tool: &str,
    cmd: &str,
    summary: &str,
    folder: &str,
    touches: &[String],
) -> Option<AutoJudgeOutcome> {
    // 1. Never allow (personal + repo) -> Deny
    if let Some(rule) = policy
        .never_allow
        .iter()
        .find(|rule| rule_matches(rule, tool, summary, folder, touches))
    {
        return Some(AutoJudgeOutcome {
            decision: JudgeDecision::Deny,
            source: DecisionSource::Rule,
            reason: format!("Blocked by Never allow rule: {rule}"),
            rule_matched: Some(rule.clone()),
            hardcoded_guardrail: false,
            auto_approved: false,
        });
    }

    // 2. Ask first (personal + repo) -> Ask
    if let Some(rule) = policy
        .ask_first
        .iter()
        .find(|rule| rule_matches(rule, tool, summary, folder, touches))
    {
        return Some(AutoJudgeOutcome {
            decision: JudgeDecision::Ask,
            source: DecisionSource::Rule,
            reason: format!("Requires approval per Ask first rule: {rule}"),
            rule_matched: Some(rule.clone()),
            hardcoded_guardrail: false,
            auto_approved: false,
        });
    }

    // 3. Always allow (personal ONLY) -> Allow.
    // Never auto-allow chained/redirected shell commands unless the rule explicitly mentions chaining.
    let chained = !cmd.is_empty() && has_shell_chaining(cmd);
    if let Some(rule) = policy.always_allow.iter().find(|rule| {
        (!chained || rule_allows_chaining(rule))
            && rule_matches(rule, tool, summary, folder, touches)
    }) {
        return Some(AutoJudgeOutcome {
            decision: JudgeDecision::Allow,
            source: DecisionSource::Rule,
            reason: format!("Approved by Always allow rule: {rule}"),
            rule_matched: Some(rule.clone()),
            hardcoded_guardrail: false,
            auto_approved: true,
        });
    }

    None
}

// ---------------------------------------------------------------------------
// Judge model subprocess invocation (strictly no tools, short timeout, fail-closed)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub(super) struct RawJudgeVerdict {
    pub(super) decision: String,
    #[serde(default)]
    pub(super) reason: String,
    #[serde(default)]
    pub(super) rule_matched: Option<String>,
}
