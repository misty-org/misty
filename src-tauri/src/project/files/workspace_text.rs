// Workbench content search. Keep T3's text lookup untouched and only read files
// accepted by this worktree's own index. No external process or shell command.
use super::{index_entries, SearchHit, MAX_SEARCH_RESULTS};
use ignore::overrides::OverrideBuilder;
use std::path::Path;

#[derive(Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkspaceSearchOptions {
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    include: String,
    exclude: String,
}

fn pattern(query: &str, options: &WorkspaceSearchOptions) -> Result<regex::Regex, String> {
    if query.len() > 2048 || options.include.len() > 512 || options.exclude.len() > 512 {
        return Err("Shorten the search or file filters.".into());
    }
    let mut pattern = if options.regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    if options.whole_word {
        pattern = format!(r"\b(?:{pattern})\b");
    }
    let value = regex::RegexBuilder::new(&pattern)
        .case_insensitive(!options.case_sensitive)
        .size_limit(1024 * 1024)
        .dfa_size_limit(1024 * 1024)
        .build()
        .map_err(|_| "Check your search expression.")?;
    if value.is_match("") {
        return Err("Use a search expression that matches some text.".into());
    }
    Ok(value)
}

fn excerpt(path: &str, line_number: usize, line: &str, found: regex::Match<'_>) -> SearchHit {
    // CodeMirror and DOM string offsets both count UTF-16 code units.
    let prefix = &line[..found.start()];
    let start = prefix.char_indices().rev().nth(38).map_or(0, |(i, _)| i);
    let text: String = line[start..].chars().take(220).collect();
    let offset = line[start..found.start()].encode_utf16().count();
    let end = (offset + found.as_str().encode_utf16().count()).min(text.encode_utf16().count());
    SearchHit {
        path: path.to_owned(),
        line: line_number,
        text,
        column: Some(prefix.encode_utf16().count() + 1),
        highlight: Some([offset, end]),
    }
}

// Orca's folder search escapes commas along with the glob metacharacters.
// An escaped comma belongs to the same literal folder, never another pattern.
fn pattern_list(list: &str) -> impl Iterator<Item = &str> {
    let mut escaped = false;
    list.split(move |ch: char| {
        let split = ch == ',' && !escaped;
        escaped = ch == '\\' && !escaped;
        split
    })
    .map(str::trim)
    .filter(|entry| !entry.is_empty())
}

pub(super) fn search(
    root: &Path,
    query: &str,
    options: WorkspaceSearchOptions,
) -> Result<Vec<SearchHit>, String> {
    let mut hits = Vec::new();
    if query.trim().is_empty() {
        return Ok(hits);
    }
    let expression = pattern(query, &options)?;
    let mut filters = OverrideBuilder::new(root);
    for (list, exclude) in [(&options.include, false), (&options.exclude, true)] {
        for item in pattern_list(list) {
            if item.starts_with(['!', '#']) {
                return Err("Enter file globs without ! or # prefixes.".into());
            }
            let pattern = if exclude {
                format!("!{item}")
            } else {
                item.to_owned()
            };
            filters
                .add(&pattern)
                .map_err(|_| "Check your include and exclude filters.")?;
        }
    }
    let filters = filters.build().map_err(|_| "Check your file filters.")?;
    for entry in index_entries(root, true) {
        if entry.is_dir || filters.matched(Path::new(&entry.rel), false).is_ignore() {
            continue;
        }
        let path = root.join(&entry.rel);
        if ::files::fs::canonicalize(&path).ok().as_ref() != Some(&path)
            || !::files::fs::symlink_metadata(&path).is_ok_and(|metadata| {
                metadata.is_file() && metadata.len() <= super::MAX_READ_BYTES as u64
            })
        {
            continue;
        }
        let Ok(file) = super::super::read_file_blocking(&path) else {
            continue;
        };
        let Some(content) = file.text.filter(|_| !file.truncated) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            if let Some(found) = expression.find(line) {
                hits.push(excerpt(&entry.rel, index + 1, line, found));
                if hits.len() >= MAX_SEARCH_RESULTS {
                    return Ok(hits);
                }
            }
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn find_in_folder_keeps_nested_names_and_glob_characters_literal() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for folder in [
            "src/a,b[1]",
            "src/a,b1",
            "nested/src/a,b[1]",
            "b1",
            "src/a,b[1]/docs",
        ] {
            let path = root.join(folder);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("file.ts"), "needle").unwrap();
        }
        let hits = search(
            &root,
            "needle",
            WorkspaceSearchOptions {
                include: r"src/a\,b\[1\]/**".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|hit| hit.path.starts_with("src/a,b[1]/")));
        assert_eq!(
            pattern_list(r"a\,b,c").collect::<Vec<_>>(),
            vec![r"a\,b", "c"]
        );
    }
    #[test]
    fn filters_by_glob_and_regex_and_reports_editor_columns() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for name in ["demo.rs", "other.rs", "demo.js", ".secret"] {
            std::fs::write(
                root.join(name),
                "ignored\n🪸Hello World and hello world\nhellos world",
            )
            .unwrap();
        }
        let hits = search(
            &root,
            "[H]ello",
            WorkspaceSearchOptions {
                regex: true,
                case_sensitive: true,
                whole_word: true,
                include: "*.rs".into(),
                exclude: "other.rs".into(),
            },
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "demo.rs");
        assert_eq!(hits[0].line, 2);
        assert_eq!(hits[0].column, Some(3));
        assert_eq!(hits[0].highlight, Some([2, 7]));
        assert!(search(
            &root,
            "(",
            WorkspaceSearchOptions {
                regex: true,
                ..Default::default()
            }
        )
        .is_err());
        assert_eq!(
            search(
                &root,
                "hello",
                WorkspaceSearchOptions {
                    whole_word: true,
                    ..Default::default()
                }
            )
            .unwrap()
            .len(),
            3
        );
    }
}
