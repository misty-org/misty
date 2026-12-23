use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use ::files::{
    disk::{walk, ItemKind},
    Access,
};
use serde_json::{json, Value};

use super::{admit, optional, text};
use crate::files::{agent_authorize, failed, gated};

const FILE_MOST: u64 = 5 * 1024 * 1024;
const VISIT_MOST: usize = 50_000;
const SEARCH_TIME: Duration = Duration::from_secs(15);
const LINE_SHOWN: usize = 300;
const LINES_PER_FILE: usize = 20;

fn relative_text(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn roots() -> Result<Vec<PathBuf>, String> {
    let caller =
        agent_authorize::caller().ok_or("Say folder: the full path of the folder to search.")?;
    let mut roots: Vec<PathBuf> = agent_authorize::chat_folder(&caller).into_iter().collect();
    roots.extend(
        caller
            .db(|connection| crate::agents::file_grants::live_on(connection, &caller.agent))?
            .into_iter()
            .map(|grant| grant.root),
    );
    roots.sort();
    roots.dedup();
    let admitted: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| crate::files::agent_paths::admit_path(root, Access::Read).ok())
        .collect();
    if admitted.is_empty() {
        return Err(
            "Say folder: the person gave you no folder and your chat has no folder yet.".to_owned(),
        );
    }
    Ok(admitted)
}

fn skipped(name: &str, relative: &str, folder: bool) -> bool {
    if name.starts_with('.') {
        return true;
    }
    let shown = if folder {
        format!("{relative}/_")
    } else {
        relative.to_owned()
    };
    crate::artifacts::guard::refused(&shown).is_some()
}

struct Search<'a> {
    words: &'a [String],
    limit: usize,
    found: Vec<Value>,
}

impl Search<'_> {
    fn file(&mut self, path: &Path) -> bool {
        let Ok(file) = gated::open_read_for(path, walk::WalkFor::Agent) else {
            return true;
        };
        let mut reader = BufReader::new(file);
        match reader.fill_buf() {
            Ok(head) if !head.contains(&0) => {}
            _ => return true,
        }
        let mut line = Vec::new();
        let (mut number, mut here) = (0u64, 0usize);
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return true,
                Ok(_) => {}
            }
            number += 1;
            let text = String::from_utf8_lossy(&line);
            let lower = text.to_lowercase();
            if !self.words.iter().all(|word| lower.contains(word.as_str())) {
                continue;
            }
            let mut shown: String = text.trim().chars().take(LINE_SHOWN).collect();
            if text.trim().chars().count() > LINE_SHOWN {
                shown.push('…');
            }
            self.found.push(json!({
                "path": path.display().to_string(),
                "line": number,
                "text": shown,
            }));
            here += 1;
            if self.found.len() >= self.limit {
                return false;
            }
            if here >= LINES_PER_FILE {
                return true;
            }
        }
    }
}

pub(super) fn search_content(input: &Value) -> Result<Value, String> {
    let query = text(input, "query")?;
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let limit = input["limit"].as_u64().unwrap_or(20).clamp(1, 50) as usize;
    let roots = match optional(input, "folder") {
        Some(folder) => vec![admit(folder, Access::Read)?],
        None => roots()?,
    };
    let started = Instant::now();
    let closed = agent_authorize::closed_folders()?;
    let (mut seen, mut complete) = (0usize, true);
    let mut search = Search {
        words: &words,
        limit,
        found: Vec::new(),
    };
    let mut searched = Vec::new();
    for root in &roots {
        if !complete {
            break;
        }
        let before = search.found.len();
        walk::walk(root, Access::Read, walk::WalkFor::Agent, &mut |step| {
            seen += 1;
            if seen > VISIT_MOST || started.elapsed() > SEARCH_TIME {
                complete = false;
                return Ok(walk::WalkFlow::Stop);
            }
            let name = step.item.name.to_string_lossy();
            let relative = relative_text(step.relative);
            let folder = step.item.kind == ItemKind::Dir;
            if (folder && closed.hold(step.dir, &step.item.name))
                || skipped(&name, &relative, folder)
            {
                return Ok(if folder {
                    walk::WalkFlow::SkipDir
                } else {
                    walk::WalkFlow::Continue
                });
            }
            if step.item.kind != ItemKind::File || step.item.len > FILE_MOST {
                return Ok(walk::WalkFlow::Continue);
            }
            if !search.file(&step.dir.path().join(&step.item.name)) {
                complete = false;
                return Ok(walk::WalkFlow::Stop);
            }
            Ok(walk::WalkFlow::Continue)
        })
        .map_err(|error| failed(root, error))?;
        // A folder the person took back while it was searched gives nothing away.
        if crate::files::agent_paths::admit_path(root, Access::Read).is_ok() {
            searched.push(root);
        } else {
            search.found.truncate(before);
        }
    }
    Ok(json!({
        "query": query,
        "searched": searched.iter().map(|root| root.display().to_string()).collect::<Vec<_>>(),
        "results": search.found,
        "complete": complete,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_dependencies_and_hidden_files_are_never_searched() {
        assert!(skipped(".env", ".env", false));
        assert!(skipped(".git", ".git", true));
        assert!(skipped("node_modules", "app/node_modules", true));
        assert!(skipped("server.pem", "certs/server.pem", false));
        assert!(!skipped("notes.md", "docs/notes.md", false));
        assert!(!skipped("docs", "docs", true));
    }

    #[test]
    fn finds_lines_that_hold_every_word() {
        let root = tempfile::Builder::new()
            .prefix("misty-agent-search-")
            .tempdir()
            .unwrap();
        let path = root.path().join("trip.md");
        std::fs::write(&path, "Day one\nThe Quokka beach trip\nquokka only\n").unwrap();
        let words = vec!["quokka".to_owned(), "beach".to_owned()];
        let mut search = Search {
            words: &words,
            limit: 10,
            found: Vec::new(),
        };
        assert!(search.file(&path));
        assert_eq!(search.found.len(), 1);
        assert_eq!(search.found[0]["line"], 2);
        assert_eq!(search.found[0]["text"], "The Quokka beach trip");
        let binary = root.path().join("blob.bin");
        std::fs::write(&binary, [b'q', 0, b'u']).unwrap();
        let mut search = Search {
            words: &words,
            limit: 10,
            found: Vec::new(),
        };
        assert!(search.file(&binary));
        assert!(search.found.is_empty());
    }
}
