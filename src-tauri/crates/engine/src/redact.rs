use std::sync::LazyLock;

use regex::Regex;

static SECRETS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)sk-[A-Za-z0-9_-]+",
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
