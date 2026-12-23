#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};

/// The disk layer's module, under the crate's name today and the one it had before.
const CRATES: [&str; 2] = ["files", "file_access"];
const LAYER: &str = "disk";

/// The places outside `files/` that reach the disk layer themselves, each by its exact path.
/// `permissions/disk.rs` holds the person's answer and turns the gate for Files on and off.
/// Files' storage places land what they fetch the same way as Files does, and `file_grants.rs` only
/// asks whether a folder is a whole drive.
const ALLOWED: [&str; 8] = [
    "agents/file_grants.rs",
    "engines/skill_manifest.rs",
    "permissions/disk.rs",
    "project/files/workspace_mutation.rs",
    "project/files/workspace_mutation/review.rs",
    "project/terminal/workspace_storage.rs",
    "sources_app/transfer/copy.rs",
    "sources_app/transfer/land.rs",
];

fn allowed(relative: &Path) -> bool {
    relative.starts_with("files") || ALLOWED.iter().any(|path| relative == Path::new(path))
}

/// The code split into names and punctuation, without comments, text and character literals.
fn tokens(code: &str) -> Vec<String> {
    let code: Vec<char> = code.chars().collect();
    let char_at = |at: usize| code.get(at).copied().unwrap_or('\0');
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < code.len() {
        let character = code[at];
        if character == '/' && char_at(at + 1) == '/' {
            while at < code.len() && code[at] != '\n' {
                at += 1;
            }
        } else if character == '/' && char_at(at + 1) == '*' {
            let mut depth = 1;
            at += 2;
            while depth > 0 && at < code.len() {
                match (code[at], char_at(at + 1)) {
                    ('/', '*') => {
                        depth += 1;
                        at += 1;
                    }
                    ('*', '/') => {
                        depth -= 1;
                        at += 1;
                    }
                    _ => {}
                }
                at += 1;
            }
        } else if character == '"' {
            at += 1;
            while at < code.len() && code[at] != '"' {
                at += if code[at] == '\\' { 2 } else { 1 };
            }
            at += 1;
        } else if character == '\'' && char_at(at + 1) == '\\' {
            at += 3;
            while at < code.len() && code[at] != '\'' {
                at += 1;
            }
            at += 1;
        } else if character == '\'' && char_at(at + 2) == '\'' {
            at += 3;
        } else if character == ':' && char_at(at + 1) == ':' {
            tokens.push("::".to_owned());
            at += 2;
        } else if character.is_alphanumeric() || character == '_' {
            let start = at;
            while char_at(at).is_alphanumeric() || char_at(at) == '_' {
                at += 1;
            }
            let name: String = code[start..at].iter().collect();
            let hashes = (at..).take_while(|next| char_at(*next) == '#').count();
            if matches!(name.as_str(), "r" | "br" | "cr") && char_at(at + hashes) == '"' {
                at += hashes + 1;
                while at < code.len()
                    && !(code[at] == '"' && (1..=hashes).all(|more| char_at(at + more) == '#'))
                {
                    at += 1;
                }
                at += hashes + 1;
            } else {
                tokens.push(name);
            }
        } else {
            if !character.is_whitespace() {
                tokens.push(character.to_string());
            }
            at += 1;
        }
    }
    tokens
}

/// Whether the code names the disk layer, written out as one path or inside a grouped `use`.
fn reaches_the_disk(code: &str) -> bool {
    let tokens = tokens(code);
    let token = |at: usize| tokens.get(at).map(String::as_str).unwrap_or("");
    for at in 0..tokens.len() {
        if !CRATES.contains(&token(at)) || token(at + 1) != "::" {
            continue;
        }
        // `crate::files`, `super::files` and the like are this app's own folder.
        if at >= 2 && token(at - 1) == "::" {
            let before = token(at - 2);
            if before == "crate" || before == "super" || before == "self" {
                continue;
            }
        }
        if token(at + 2) == LAYER {
            return true;
        }
        if token(at + 2) != "{" {
            continue;
        }
        let mut depth = 1;
        let mut next = at + 3;
        while depth > 0 && next < tokens.len() {
            match token(next) {
                "{" => depth += 1,
                "}" => depth -= 1,
                LAYER if depth == 1 && matches!(token(next - 1), "{" | ",") => return true,
                _ => {}
            }
            next += 1;
        }
    }
    false
}

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(items) = std::fs::read_dir(folder) else {
        return;
    };
    for item in items.filter_map(Result::ok) {
        let path = item.path();
        let name = item.file_name();
        if name == "target" || name == "node_modules" {
            continue;
        }
        match item.file_type() {
            Ok(kind) if kind.is_dir() => rust_files(&path, found),
            Ok(kind) if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") => {
                found.push(path)
            }
            _ => {}
        }
    }
}

fn reaching(source: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    rust_files(source, &mut files);
    files
        .into_iter()
        .filter(|path| std::fs::read_to_string(path).is_ok_and(|text| reaches_the_disk(&text)))
        .filter_map(|path| path.strip_prefix(source).ok().map(Path::to_path_buf))
        .collect()
}

fn offenders(source: &Path) -> Vec<String> {
    let mut offenders: Vec<String> = reaching(source)
        .into_iter()
        .filter(|relative| !allowed(relative))
        .map(|relative| relative.display().to_string())
        .collect();
    offenders.sort();
    offenders
}

#[test]
fn only_files_reaches_the_disk() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let offenders = offenders(&source);
    assert!(
        offenders.is_empty(),
        "only src/files may reach the disk; found it in: {offenders:?}"
    );
}

#[test]
fn every_allowed_place_still_reaches_the_disk() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let reaching = reaching(&source);
    for path in ALLOWED {
        assert!(
            reaching.iter().any(|found| found == Path::new(path)),
            "{path} no longer reaches the disk; take it off the list"
        );
    }
}

#[test]
fn an_offender_is_found_however_it_names_the_disk() {
    let root = tempfile::tempdir().unwrap();
    let put = |path: &str, code: &str| {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, code).unwrap();
    };
    put(
        "agents/plain.rs",
        "fn a() { ::files::disk::allow_files(); }",
    );
    put("agents/short.rs", "use files::disk::CheckedDir;");
    put("agents/old.rs", "use file_access::disk::fs_disk;");
    put(
        "agents/grouped.rs",
        "use ::files::{\n    fs,\n    disk::{\n        CheckedDir,\n    },\n};",
    );
    put("agents/alias.rs", "use ::files::{disk as gate, Access};");
    put(
        "project/files/workspace_mutation/other.rs",
        "use ::files::disk;",
    );
    put("project/files/workspace_mutation.rs", "use ::files::disk;");
    put(
        "agents/after_quotes.rs",
        "const Q: char = '\"'; const R: &str = r#\"a \" b\"#; fn a<'a>() { ::files::disk::revoke_files() }",
    );
    put("files/watch.rs", "use ::files::disk::CheckedDir;");
    put(
        "agents/fine.rs",
        "// ::files::disk is only named here\nuse ::files::{fs, Access};\nuse crate::files::disk_usage;\nconst A: &str = \"files::disk\";",
    );
    assert_eq!(
        offenders(root.path()),
        [
            "agents/after_quotes.rs",
            "agents/alias.rs",
            "agents/grouped.rs",
            "agents/old.rs",
            "agents/plain.rs",
            "agents/short.rs",
            "project/files/workspace_mutation/other.rs",
        ]
    );
}

#[test]
fn the_allowed_places_are_files_and_the_list() {
    assert!(allowed(Path::new("files/trash.rs")));
    assert!(allowed(Path::new("engines/skill_manifest.rs")));
    assert!(!allowed(Path::new("agents/file_grants.rs")));
    assert!(!allowed(Path::new("agents/run_control/tool_policy.rs")));
}
