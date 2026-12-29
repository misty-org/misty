//! The `@` lookup of a message: files and folders of a project by a few letters of their path.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::project::disk;

const HEAVY: [&str; 3] = [".git", "node_modules", "target"];
const MOST: usize = 40;
const WALK_LIMIT: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundItem {
    pub path: String,
    pub relative: String,
    pub is_dir: bool,
}

/// The items whose path has every word of the query, the closest names first.
pub fn find_files(root: &Path, query: &str) -> Vec<FoundItem> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|word| !word.is_empty())
        .collect();
    let mut found: Vec<(usize, FoundItem)> = Vec::new();
    let mut queue = std::collections::VecDeque::from([root.to_path_buf()]);
    let mut seen = 0usize;
    while let Some(folder) = queue.pop_front() {
        let Ok(items) = disk::read_dir(&folder) else {
            continue;
        };
        for item in items.flatten() {
            seen += 1;
            if seen > WALK_LIMIT {
                queue.clear();
                break;
            }
            let name = item.file_name().to_string_lossy().to_string();
            let Ok(kind) = item.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            let is_dir = kind.is_dir();
            if is_dir && (HEAVY.contains(&name.as_str()) || name.starts_with('.')) {
                continue;
            }
            let path = item.path();
            let relative = path
                .strip_prefix(root)
                .map(|inside| inside.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| name.clone());
            if is_dir {
                queue.push_back(path.clone());
            }
            let lower = relative.to_lowercase();
            if !words.iter().all(|word| lower.contains(word.as_str())) {
                continue;
            }
            let name_lower = name.to_lowercase();
            let in_name = words
                .iter()
                .filter(|word| name_lower.contains(word.as_str()))
                .count();
            let rank = (words.len() - in_name) * 1000 + relative.len();
            found.push((
                rank,
                FoundItem {
                    path: path.to_string_lossy().to_string(),
                    relative,
                    is_dir,
                },
            ));
        }
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().take(MOST).map(|(_, item)| item).collect()
}

#[cfg(test)]
mod find_tests {
    use super::find_files;

    #[test]
    fn finds_by_every_word_and_skips_heavy_folders() {
        let root = std::env::temp_dir().join(format!("misty-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src/app")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(root.join("src/app/main.ts"), "").unwrap();
        std::fs::write(root.join("node_modules/pkg/main.ts"), "").unwrap();
        std::fs::write(root.join("README.md"), "").unwrap();
        let found = find_files(&root, "app main");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].relative, "src/app/main.ts");
        assert!(find_files(&root, "").len() >= 4);
        let _ = std::fs::remove_dir_all(&root);
    }
}
