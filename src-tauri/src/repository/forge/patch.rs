// Adapted from Orca's native-chat-unified-patch.ts and commit-message-prompt.ts.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
use super::GitDiffFile;

// Git C-quotes path bytes containing tabs, quotes, backslashes and, by
// default, non-ASCII text. Decode octets before interpreting UTF-8.
fn unquote(value: &str) -> Option<String> {
    if !value.starts_with('"') {
        return Some(value.to_owned());
    }
    let mut input = value.strip_prefix('"')?.strip_suffix('"')?.bytes();
    let mut output = Vec::new();
    while let Some(byte) = input.next() {
        if byte != b'\\' {
            output.push(byte);
            continue;
        }
        output.push(match input.next()? {
            b'a' => 7,
            b'b' => 8,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 11,
            b'f' => 12,
            b'r' => b'\r',
            literal @ (b'"' | b'\\') => literal,
            first @ b'0'..=b'3' => {
                let mut octet = first - b'0';
                for _ in 0..2 {
                    let next = input.next()?;
                    if !(b'0'..=b'7').contains(&next) {
                        return None;
                    }
                    octet = octet * 8 + (next - b'0');
                }
                octet
            }
            _ => return None,
        });
    }
    String::from_utf8(output).ok()
}

fn source_path(value: &str) -> Option<String> {
    // A single tab separates the timestamp or terminates a path with spaces.
    let path = unquote(value.split('\t').next()?)?;
    if path == "/dev/null" || path.is_empty() {
        return None;
    }
    Some(
        path.strip_prefix("a/")
            .or_else(|| path.strip_prefix("b/"))
            .unwrap_or(&path)
            .to_owned(),
    )
}

fn header_paths(header: &str) -> (Option<String>, Option<String>) {
    // For mode-only and binary changes the header may be the only path
    // information. Prefer equal halves even for names containing " b/".
    let is_separator = |tail: &str| tail.starts_with(" b/") || tail.starts_with(" \"b/");
    let midpoint = header.len() / 2;
    if header.len() % 2 == 1 && header.get(midpoint..).is_some_and(is_separator) {
        let left = source_path(&header[..midpoint]);
        let right = source_path(&header[midpoint + 1..]);
        if left == right {
            return (left, right);
        }
    }
    if let Some(i) = header.rfind(" \"b/").or_else(|| header.rfind(" b/")) {
        return (source_path(&header[..i]), source_path(&header[i + 1..]));
    }
    (None, None)
}

fn section(patch: &str) -> Option<GitDiffFile> {
    let mut lines = patch.lines();
    let header = lines.next()?.strip_prefix("diff --git ")?;
    let (mut old, mut new) = header_paths(header);
    let (mut added, mut removed) = (0, 0);
    let mut in_hunk = false;
    for line in lines {
        if line.starts_with("@@ ") {
            in_hunk = true;
        } else if in_hunk {
            // A source line can itself look like a file header.
            added += u32::from(line.starts_with('+'));
            removed += u32::from(line.starts_with('-'));
        } else if let Some(rest) = line.strip_prefix("--- ") {
            old = source_path(rest);
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            new = source_path(rest);
        } else if let Some(rest) = line
            .strip_prefix("rename from ")
            .or_else(|| line.strip_prefix("copy from "))
        {
            old = unquote(rest);
        } else if let Some(rest) = line
            .strip_prefix("rename to ")
            .or_else(|| line.strip_prefix("copy to "))
        {
            new = unquote(rest);
        }
    }
    let path = new.or_else(|| old.take())?;
    Some(GitDiffFile {
        previous_path: old.filter(|p| p != &path),
        path,
        added,
        removed,
        patch: patch.to_owned(),
    })
}

pub(super) fn split_unified_patch(patch: &str) -> Vec<GitDiffFile> {
    // Keep all boundary newlines with the preceding section. Preserve CRLF
    // and the original final newline so the UI can reuse the exact patch.
    let mut files = Vec::new();
    let mut start = 0;
    for (offset, _) in patch.match_indices("\ndiff --git ") {
        if let Some(file) = section(&patch[start..=offset]) {
            files.push(file);
        }
        start = offset + 1;
    }
    if let Some(file) = section(&patch[start..]) {
        files.push(file);
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_boundaries_and_hunk_content_that_looks_like_headers() {
        let patch = "diff --git a/file name b/file name\n--- a/file name\t\n+++ b/file name\t\n@@ -1 +1 @@\n--- a/old\r\n+++ b/new\r\ndiff --git a/old file b/old file\n--- a/old file\t\n+++ /dev/null\n@@ -1 +0,0 @@\n-gone";
        let files = split_unified_patch(patch);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "file name");
        assert_eq!((files[0].added, files[0].removed), (1, 1));
        assert_eq!(files[1].path, "old file");
        assert_eq!(files[1].previous_path, None);
        assert_eq!(format!("{}{}", files[0].patch, files[1].patch), patch);
    }

    #[test]
    fn handles_rename_only_quoted_headers_and_binary_paths() {
        let patch = r#"diff --git a/old name "b/caf\303\251\tfile"
similarity index 100%
rename from old name
rename to "caf\303\251\tfile"
diff --git a/path b/photo b/path b/photo
Binary files a/path b/photo and b/path b/photo differ
diff --git "a/\"q\"\n\377" "b/\"q\"\n\377"
old mode 100644
new mode 100755
"#;
        let files = split_unified_patch(patch);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "café\tfile");
        assert_eq!(files[0].previous_path.as_deref(), Some("old name"));
        assert_eq!(files[1].path, "path b/photo");
        assert_eq!(files[1].previous_path, None);
        assert_eq!(unquote(r#""a/\"q\"\n""#).unwrap(), "a/\"q\"\n");
    }
}
