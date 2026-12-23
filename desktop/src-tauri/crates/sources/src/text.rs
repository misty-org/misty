// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! What a file says, for the content index. Plain text and code are read here. PDFs and Office
//! files are read by the app's confined document reader, given through `set_reader`, so a hostile
//! file never reaches a parser in this process; with no reader set they say nothing.
use std::future::Future;
use std::pin::Pin;

const MOST_TEXT: usize = 2 * 1024 * 1024;
pub const MOST_FILE: u64 = 40 * 1024 * 1024;

const TEXT_EXTENSIONS: &[&str] = &[
    "txt",
    "md",
    "markdown",
    "mdx",
    "rst",
    "org",
    "csv",
    "tsv",
    "json",
    "jsonl",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "xml",
    "html",
    "htm",
    "css",
    "scss",
    "less",
    "js",
    "jsx",
    "mjs",
    "cjs",
    "ts",
    "tsx",
    "rs",
    "go",
    "py",
    "rb",
    "php",
    "java",
    "kt",
    "kts",
    "swift",
    "c",
    "h",
    "cc",
    "cpp",
    "hpp",
    "cs",
    "m",
    "mm",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "sql",
    "graphql",
    "proto",
    "lua",
    "r",
    "jl",
    "scala",
    "dart",
    "ex",
    "exs",
    "erl",
    "hs",
    "ml",
    "clj",
    "vue",
    "svelte",
    "astro",
    "tex",
    "bib",
    "log",
    "gitignore",
    "dockerfile",
    "makefile",
    "srt",
    "vtt",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Document,
    None,
}

pub fn kind_of(name: &str) -> Kind {
    let lower = name.to_lowercase();
    if ["dockerfile", "makefile", "readme", "license"].contains(&lower.as_str()) {
        return Kind::Text;
    }
    match lower.rsplit_once('.') {
        Some((_, "pdf" | "docx" | "pptx" | "xlsx" | "ods")) => Kind::Document,
        Some((_, extension)) if TEXT_EXTENSIONS.contains(&extension) => Kind::Text,
        _ => Kind::None,
    }
}

fn plain(bytes: &[u8]) -> Option<String> {
    if bytes.iter().take(8192).any(|byte| *byte == 0) {
        return None;
    }
    let mut text = String::from_utf8_lossy(bytes).into_owned();
    if text.len() > MOST_TEXT {
        let mut end = MOST_TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    Some(text)
}

pub type Reading = Pin<Box<dyn Future<Output = Option<String>> + Send>>;

type Reader = dyn Fn(String, Vec<u8>) -> Reading + Send + Sync;

static READER: std::sync::OnceLock<Box<Reader>> = std::sync::OnceLock::new();

pub fn set_reader(read: impl Fn(String, Vec<u8>) -> Reading + Send + Sync + 'static) {
    let _ = READER.set(Box::new(read));
}

pub async fn extract(name: &str, bytes: Vec<u8>) -> Option<String> {
    match kind_of(name) {
        Kind::Text => plain(&bytes),
        Kind::Document => READER.get()?(name.to_owned(), bytes).await,
        Kind::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_the_name() {
        assert_eq!(kind_of("Plan.MD"), Kind::Text);
        assert_eq!(kind_of("Makefile"), Kind::Text);
        assert_eq!(kind_of("report.PDF"), Kind::Document);
        assert_eq!(kind_of("photo.jpg"), Kind::None);
        assert_eq!(kind_of("server.env"), Kind::None);
        assert_eq!(kind_of("no-extension"), Kind::None);
    }

    #[test]
    fn plain_text_is_capped_on_a_character_and_binary_says_nothing() {
        assert_eq!(plain(b"hello").as_deref(), Some("hello"));
        assert_eq!(plain(b"a\0b"), None);
        let long = "\u{e9}".repeat(MOST_TEXT);
        assert_eq!(plain(long.as_bytes()).unwrap().len(), MOST_TEXT);
    }
}
