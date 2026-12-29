//! Looks for keys and passwords in what a shared turn is about to publish. It answers with the names of files only:
//! what was found never leaves this module, so it can't end up in a log, a message or on the server.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

/// Longer lines are packed code. They are only searched for the shapes of known keys.
const LONGEST_ASSIGNMENT: usize = 1_000;
const LEAST_VALUE: usize = 16;

/// Shapes that are a key wherever they stand.
static KEYS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----",
        r"\bsk-(?:ant|proj|svcacct|or)-[A-Za-z0-9_-]{16,}",
        r"\bsk-[A-Za-z0-9]{32,}",
        r"\b[sr]k_live_[A-Za-z0-9]{16,}",
        r"\bwhsec_[A-Za-z0-9+/=]{24,}",
        r"\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,})",
        r"\bgl(?:pat|dt|rt|ptt|cbt)-[A-Za-z0-9_-]{18,}",
        r"\bxox[abeoprs]-[A-Za-z0-9-]{16,}",
        r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
        r"\bAIza[0-9A-Za-z_-]{35}",
        r"\bya29\.[0-9A-Za-z_-]{30,}",
        r"\bSG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}",
        r"\bnpm_[A-Za-z0-9]{36}",
        r"\bpypi-[A-Za-z0-9_-]{40,}",
        r"\bdo[opr]_v1_[a-f0-9]{40,}",
        r"\bhf_[A-Za-z0-9]{30,}",
        r"\bmrp_[A-Za-z0-9_-]{16,}",
        r"\bAGE-SECRET-KEY-1[0-9A-Z]{50,}",
        r"_authToken=[A-Za-z0-9_-]{16,}",
    ]
    .iter()
    .filter_map(|pattern| Regex::new(pattern).ok())
    .collect()
});

/// A name that says it holds a secret, and its value.
static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)[A-Za-z0-9_.-]*(?:secret|token|passw(?:or)?d|passphrase|api[_-]?key|access[_-]?key|private[_-]?key|signing[_-]?key|encryption[_-]?key|credential)[A-Za-z0-9_.-]*["']?\s*(?::=|=>|=|:)\s*(["'`]?)([A-Za-z0-9+/_=.~!@%^&*$#-]{16,})(["'`]?)(\s*$)?"#,
    )
    .expect("the pattern for secrets is valid")
});

/// `scheme://name:password@host`
static IN_ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"[a-z][a-z0-9+.-]*://[^/\s:@"'`]+:([^/\s@"'`]{8,})@"#)
        .expect("the pattern for addresses is valid")
});

/// Files that hold secrets by their name alone. Examples of them are fine.
fn is_secret_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let file = Path::new(&lower);
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let example = [
        "example", "sample", "template", "dist", "defaults", "schema",
    ]
    .iter()
    .any(|word| name.contains(word));
    let env = name == ".env" || name.starts_with(".env.") || name.ends_with(".env");
    if env {
        return !example;
    }
    matches!(
        name.as_str(),
        "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519" | ".netrc" | ".pypirc" | ".git-credentials"
    ) || [".p12", ".pfx", ".keystore", ".jks", ".ppk"]
        .iter()
        .any(|end| name.ends_with(end))
        || lower.ends_with(".aws/credentials")
}

/// How surprising each character is, in bits. Random keys score high, words and paths low.
fn entropy(text: &str) -> f64 {
    let mut counts: HashMap<char, usize> = HashMap::new();
    for ch in text.chars() {
        *counts.entry(ch).or_default() += 1;
    }
    let total = text.chars().count() as f64;
    counts
        .values()
        .map(|count| {
            let share = *count as f64 / total;
            -share * share.log2()
        })
        .sum()
}

fn is_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    [
        "example",
        "your",
        "changeme",
        "change-me",
        "placeholder",
        "xxxx",
        "dummy",
        "fake",
        "redacted",
        "todo",
        "process.env",
        "import.meta",
        "secrets.",
        "env.",
        "vault",
        "${",
        "$(",
        "0000",
        "1234567",
        "localhost",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn looks_random(value: &str) -> bool {
    let digits = value.chars().filter(char::is_ascii_digit).count();
    let letters = value.chars().filter(char::is_ascii_alphabetic).count();
    value.chars().count() >= LEAST_VALUE
        && digits >= 2
        && letters >= 2
        && entropy(value) >= 3.3
        && !is_placeholder(value)
}

fn line_has_secret(line: &str) -> bool {
    if KEYS.iter().any(|key| key.is_match(line)) {
        return true;
    }
    if line.len() > LONGEST_ASSIGNMENT {
        return false;
    }
    if IN_ADDRESS.captures_iter(line).any(|found| {
        looks_random(&found[1]) || (found[1].len() >= 12 && !is_placeholder(&found[1]))
    }) {
        return true;
    }
    ASSIGNED.captures_iter(line).any(|found| {
        // In code a bare word is a variable's name. Only a quoted value, or one that ends the line, is a value.
        let is_quoted = !found[1].is_empty() && found[1] == found[3];
        let ends_line = found[1].is_empty() && found.get(4).is_some();
        (is_quoted || ends_line) && looks_random(&found[2])
    })
}

/// The files among `names` and in the added lines of `patch` that seem to hold a secret, without repeats.
pub fn found(names: &[String], patch: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        if !files.iter().any(|known| known == name) {
            files.push(name.to_owned());
        }
    };
    for name in names.iter().filter(|name| is_secret_file(name)) {
        add(name);
    }
    let mut file = "";
    let mut in_header = true;
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            in_header = true;
        } else if in_header {
            if let Some(name) = line.strip_prefix("+++ ") {
                let name = name.trim_end_matches('\t').trim_matches('"');
                file = name.strip_prefix("b/").unwrap_or(name);
            } else if line.starts_with("@@") {
                in_header = false;
            }
        } else if let Some(added) = line.strip_prefix('+') {
            if line_has_secret(added) {
                add(file);
            }
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(file: &str, lines: &[&str]) -> String {
        let added: String = lines.iter().map(|line| format!("+{line}\n")).collect();
        format!("diff --git a/{file} b/{file}\nindex 1..2 100644\n--- a/{file}\n+++ b/{file}\n@@ -1 +1,9 @@\n{added}")
    }

    fn has(line: &str) -> bool {
        !found(&[], &patch("src/a.ts", &[line])).is_empty()
    }

    // Put together here, so this file holds nothing that looks like a key itself.
    fn random() -> String {
        ["q7Rz", "K2mX", "9vBt", "4LpW", "s8Nd"].concat()
    }

    #[test]
    fn finds_known_keys_wherever_they_are() {
        for key in [
            ["-----BEGIN OPENSSH ", "PRIVATE KEY-----"].concat(),
            ["sk-", "ant-api03-abcdefghijklmnop"].concat(),
            ["gh", "p_abcdefghijklmnopqrstuvwxyz0123456789"].concat(),
            ["AK", "IAIOSFODNN7EXAMPL1"].concat(),
            ["xox", "b-123456789012-abcdefghijkl"].concat(),
        ] {
            assert!(has(&format!("call(\"{key}\")")), "{key}");
        }
    }

    #[test]
    fn finds_random_values_given_to_names_that_sound_secret() {
        let value = random();
        for line in [
            format!("API_KEY={value}"),
            format!("  client_secret: \"{value}\","),
            format!("const authToken = '{value}';"),
            format!("password: {value}"),
            format!("url = postgres://app:{value}@db.internal/app"),
        ] {
            assert!(has(&line), "{line}");
        }
    }

    #[test]
    fn leaves_ordinary_code_alone() {
        for line in [
            "const token = sessionTokenFromStorage2;",
            "password: \"your-password-goes-here-1\"",
            "apiKey: process.env.OPENAI_API_KEY_2024",
            "let secret_name = \"a sentence about something\";",
            "integrity sha512-Ab12Cd34Ef56Gh78Ij90Kl12Mn34Op56==",
            "tokenCount: countTokensInMessage2(text)",
            "DATABASE_URL=postgres://user:password@localhost/app",
            "secretName: my-service-credentials",
        ] {
            assert!(!has(line), "{line}");
        }
    }

    #[test]
    fn only_added_lines_count() {
        let value = random();
        let removed = format!(
            "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1 +1 @@\n-API_KEY={value}\n+API_KEY=read()\n"
        );
        assert!(found(&[], &removed).is_empty());
    }

    #[test]
    fn names_files_and_never_what_is_in_them() {
        let value = random();
        let text = format!(
            "{}{}",
            patch(
                "config/app.yml",
                &[&format!("token: {value}"), &format!("secret: {value}")]
            ),
            patch("src/a.ts", &["fine"]),
        );
        let names = [
            "config/.env".to_owned(),
            ".env.example".to_owned(),
            "keys/id_ed25519".to_owned(),
            "src/a.ts".to_owned(),
        ];
        let files = found(&names, &text);
        assert_eq!(files, ["config/.env", "keys/id_ed25519", "config/app.yml"]);
        assert!(!files.concat().contains(&value));
    }

    #[test]
    fn a_line_that_starts_with_pluses_is_not_a_file_name() {
        let value = random();
        let text = patch("a.md", &["++ b/other", &format!("api_key={value}")]);
        assert_eq!(found(&[], &text), ["a.md"]);
    }
}
