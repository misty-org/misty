use std::sync::LazyLock;

use regex::Regex;

static SECRETS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|$)",
        r"(?i)\bsk-[A-Za-z0-9_-]+",
        r"\b(?:gh[pousr]_|github_pat_|glpat-|xox[abprs]-)[A-Za-z0-9_-]{10,}",
        r"\bAKIA[0-9A-Z]{16}\b",
        r"(?i)bearer\s+\S+",
        r"(?i)api[_-]?key\s*[=:]\s*\S+",
        r"(?i)token\s*[=:]\s*\S+",
    ]
    .iter()
    .filter_map(|pattern| Regex::new(pattern).ok())
    .collect()
});

pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_owned();
    for pattern in SECRETS.iter() {
        out = pattern.replace_all(&out, "***").into_owned();
    }
    out
}

pub fn clip(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((at, _)) => text[..at].to_owned(),
        None => text.to_owned(),
    }
}

pub fn keep_tail(text: &str, max_bytes: usize) -> (&str, bool) {
    if text.len() <= max_bytes {
        return (text, false);
    }
    let mut start = text.len() - max_bytes;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    (&text[start..], true)
}

/// Text a program wrote for a terminal, without its colors and cursor moves.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if !c.is_control() || matches!(c, '\n' | '\t') {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            Some('[') => {
                for c in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        chars.next_if_eq(&'\\');
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_masked() {
        let text = "key sk-abc_123 then Bearer xyz.1 and api_key=foo token: bar";
        let out = redact_secrets(text);
        assert!(!out.contains("abc_123"));
        assert!(!out.contains("xyz.1"));
        assert!(!out.contains("foo"));
        assert!(!out.contains("bar"));
        assert!(out.starts_with("key ***"));
    }

    #[test]
    fn keys_go_and_words_that_look_like_them_stay() {
        let key = [
            "-----BEGIN RSA ",
            "PRIVATE KEY-----\nabc\n-----END RSA ",
            "PRIVATE KEY-----",
        ]
        .concat();
        let hosts = ["gh", "p_0123456789abcdef"].concat();
        assert_eq!(
            redact_secrets(&format!("a {key} b {hosts} c")),
            "a *** b *** c"
        );
        assert_eq!(
            redact_secrets("a risk-free task-list"),
            "a risk-free task-list"
        );
    }

    #[test]
    fn clip_counts_characters() {
        assert_eq!(clip("héllo", 2), "hé");
        assert_eq!(clip("hi", 10), "hi");
    }

    #[test]
    fn keep_tail_stays_on_a_char_boundary() {
        let (tail, cut) = keep_tail("aé€b", 4);
        assert!(cut);
        assert_eq!(tail, "€b");
        let (tail, cut) = keep_tail("abc", 4);
        assert!(!cut);
        assert_eq!(tail, "abc");
    }
}
