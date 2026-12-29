//! Files a person attaches to a message: what they are called on disk and how the agent is told about them.

use std::path::PathBuf;

/// A name that is safe in one folder, whatever the attachment was called.
pub fn file_name(name: &str, mime: &str, index: usize) -> String {
    let base: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .take(120)
        .collect();
    let base = base.trim().trim_start_matches('.');
    let base = if base.is_empty() {
        format!("attachment-{}", index + 1)
    } else {
        base.to_string()
    };
    let lower = base.to_ascii_lowercase();
    if mime.starts_with("text/") && (!base.contains('.') || lower.ends_with(".docx")) {
        format!("{base}.txt")
    } else {
        base
    }
}

/// Agents read other files than images with their own tools, so the message names them.
pub fn with_attached_files(prompt: String, files: &[PathBuf]) -> String {
    if files.is_empty() || prompt.trim_start().starts_with('/') {
        return prompt;
    }
    let list: Vec<String> = files
        .iter()
        .map(|path| format!("- {}", path.display()))
        .collect();
    format!(
        "{prompt}\n\n(I attached {}. Read {} with your file tools before answering:)\n{}",
        if files.len() == 1 {
            "a file"
        } else {
            "these files"
        },
        if files.len() == 1 { "it" } else { "them" },
        list.join("\n")
    )
}
