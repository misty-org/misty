// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! What a file says, for the content index: plain text and code as they are, PDFs through
//! pdf-extract, Word, OpenDocument and PowerPoint files from the XML inside their zip. At most a
//! couple of megabytes of text per file, and nothing from files whose kind says nothing to search.
use std::io::Read;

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
    "env",
    "gitignore",
    "dockerfile",
    "makefile",
    "srt",
    "vtt",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Pdf,
    OfficeXml,
    None,
}

pub fn kind_of(name: &str) -> Kind {
    let lower = name.to_lowercase();
    let extension = lower.rsplit('.').next().unwrap_or("");
    if lower == "dockerfile" || lower == "makefile" || lower == "readme" || lower == "license" {
        return Kind::Text;
    }
    if !lower.contains('.') {
        return Kind::None;
    }
    match extension {
        "pdf" => Kind::Pdf,
        "docx" | "pptx" | "odt" | "odp" | "ods" | "xlsx" => Kind::OfficeXml,
        other if TEXT_EXTENSIONS.contains(&other) => Kind::Text,
        _ => Kind::None,
    }
}

fn capped(mut text: String) -> String {
    if text.len() > MOST_TEXT {
        let mut end = MOST_TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

fn plain(bytes: &[u8]) -> Option<String> {
    if bytes.iter().take(8192).any(|byte| *byte == 0) {
        return None;
    }
    Some(capped(String::from_utf8_lossy(bytes).into_owned()))
}

fn strip_xml(xml: &str, breaks: &[&str]) -> String {
    let mut out = String::with_capacity(xml.len() / 3);
    let mut inside = false;
    let mut tag = String::new();
    for c in xml.chars() {
        match c {
            '<' => {
                inside = true;
                tag.clear();
            }
            '>' if inside => {
                inside = false;
                let name = tag.trim_start_matches('/');
                if breaks.iter().any(|end| name.starts_with(end)) {
                    out.push('\n');
                }
            }
            _ if inside => tag.push(c),
            _ => out.push(c),
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn office(bytes: &[u8]) -> Option<String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut names: Vec<String> = archive
        .file_names()
        .filter(|name| {
            *name == "word/document.xml"
                || *name == "content.xml"
                || (name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
                || *name == "xl/sharedStrings.xml"
        })
        .map(str::to_owned)
        .collect();
    names.sort();
    let mut text = String::new();
    for name in names {
        let mut xml = String::new();
        let mut entry = archive.by_name(&name).ok()?;
        entry
            .by_ref()
            .take(MOST_TEXT as u64 * 4)
            .read_to_string(&mut xml)
            .ok()?;
        text.push_str(&strip_xml(&xml, &["w:p", "a:p", "text:p", "si"]));
        text.push('\n');
        if text.len() > MOST_TEXT {
            break;
        }
    }
    Some(capped(text))
}

fn pdf(bytes: &[u8]) -> Option<String> {
    std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes).ok())
        .ok()
        .flatten()
        .map(capped)
}

pub fn extract(name: &str, bytes: &[u8]) -> Option<String> {
    let text = match kind_of(name) {
        Kind::Text => plain(bytes),
        Kind::Pdf => pdf(bytes),
        Kind::OfficeXml => office(bytes),
        Kind::None => None,
    }?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_come_from_names() {
        assert_eq!(kind_of("notes.MD"), Kind::Text);
        assert_eq!(kind_of("Report.pdf"), Kind::Pdf);
        assert_eq!(kind_of("plan.docx"), Kind::OfficeXml);
        assert_eq!(kind_of("photo.jpg"), Kind::None);
        assert_eq!(kind_of("Makefile"), Kind::Text);
    }

    #[test]
    fn xml_keeps_its_words_and_paragraphs() {
        let xml = "<w:p><w:r><w:t>Hello &amp; welcome</w:t></w:r></w:p><w:p><w:t>Two</w:t></w:p>";
        assert_eq!(strip_xml(xml, &["w:p"]).trim(), "Hello & welcome\n\nTwo");
    }

    #[test]
    fn binary_text_is_skipped() {
        assert!(extract("a.txt", b"ab\0cd").is_none());
        assert_eq!(extract("a.txt", b" hi ").as_deref(), Some("hi"));
    }
}
