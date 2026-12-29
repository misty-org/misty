// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! What a path an agent names really is, for the app and for its background program: where it leads
//! once every link is followed, whether that is inside a folder the agent may use, and whether it is
//! one of the files that tell agents how to work, however the name is spelled.
use std::{
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

use crate::files::{
    disk::{walk, WalkFlow, WalkFor},
    Access,
};

const AGENT_FILES: &[&str] = &[
    "agents.md",
    "agent.md",
    "claude.md",
    "skill.md",
    "gemini.md",
    "agents~1.md",
    "claude~1.md",
    "git~1",
    ".mcp.json",
    ".cursorrules",
];

/// What is in these folders tells an agent how to work, or what it runs without asking.
const AGENT_FOLDERS: &[(&str, &str)] = &[
    (".agents", "skills"),
    (".claude", "agents"),
    (".claude", "commands"),
    (".claude", "hooks"),
    (".claude", "settings.json"),
    (".claude", "settings.local.json"),
    (".claude", "skills"),
    (".codex", "config.toml"),
    (".codex", "rules"),
    (".cursor", "hooks.json"),
    (".cursor", "mcp.json"),
    (".cursor", "rules"),
    (".gemini", "settings.json"),
    (".github", "workflows"),
    (".grok", "config.toml"),
];

/// Why an agent may not change such a file.
pub const THEIRS: &str = "It tells agents how to work, so it stays the person's.";

/// A character that shows nothing, so a name with it looks like one without it.
pub fn ignorable(c: char) -> bool {
    matches!(c,
        '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}')
}

fn fold(name: &OsStr) -> String {
    let text = name.to_string_lossy();
    let text = text.split(':').next().unwrap_or("");
    let kept: String = text.chars().filter(|c| !ignorable(*c)).collect();
    kept.trim_end_matches(['.', ' ']).to_lowercase()
}

/// The part of a path that tells agents how to work, which only the person changes.
pub fn protected(path: &Path) -> Option<String> {
    let parts: Vec<String> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(fold(name)),
            _ => None,
        })
        .collect();
    for (index, part) in parts.iter().enumerate() {
        if AGENT_FILES.contains(&part.as_str()) {
            return Some(part.clone());
        }
        if let Some(next) = parts.get(index + 1) {
            if AGENT_FOLDERS
                .iter()
                .any(|(folder, inner)| part == folder && next == inner)
            {
                return Some(format!("{part}/{next}"));
            }
        }
    }
    None
}

fn same_name(a: &OsStr, b: &OsStr) -> bool {
    if cfg!(any(target_os = "macos", windows)) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

pub fn inside(path: &Path, root: &Path) -> bool {
    let mut path = path.components();
    for part in root.components() {
        match path.next() {
            Some(next) if same_name(next.as_os_str(), part.as_os_str()) => {}
            _ => return false,
        }
    }
    true
}

/// Where a path really is, with every link followed. This works for places no one has opened yet,
/// because what an agent asks for has to be known before the person is asked about it.
pub fn resolve(path: &Path) -> Result<PathBuf, String> {
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return Err("Agents name paths without \"..\".".into());
    }
    for existing in path.ancestors() {
        if let Ok(meta) = std::fs::symlink_metadata(existing) {
            if meta.file_type().is_symlink() && std::fs::metadata(existing).is_err() {
                return Err("That path goes through a link that points nowhere.".into());
            }
            break;
        }
    }
    crate::files::resolve_real_path(path).map_err(|error| error.to_string())
}

/// How many items of a folder are looked at before it is moved or removed.
const LOOKED_AT_MOST: usize = 1_000_000;

/// What installed packages bring along is theirs, and an install brings it back.
fn installed(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str() == "node_modules")
}

/// Refuses to move, rename or remove a folder when that would take away a file that tells agents
/// how to work, or make one: `target` is where the folder goes, if anywhere. Both are real paths.
pub fn instructions_inside(source: &Path, target: Option<&Path>) -> Result<(), String> {
    if !std::fs::symlink_metadata(source).is_ok_and(|meta| meta.is_dir()) {
        return Ok(());
    }
    let name = crate::files::agent_files::display_name(source);
    let (mut seen, mut found) = (0, None);
    walk::walk(source, Access::Read, WalkFor::Agent, &mut |step| {
        seen += 1;
        let ends = [Some(source), target]
            .into_iter()
            .flatten()
            .map(|end| end.join(step.relative));
        for path in ends {
            if protected(&path).is_some() && !installed(&path) {
                found = Some(step.relative.to_path_buf());
            }
        }
        Ok(if found.is_some() || seen > LOOKED_AT_MOST {
            WalkFlow::Stop
        } else {
            WalkFlow::Continue
        })
    })
    .map_err(|error| format!("{name}: {error}"))?;
    match found {
        Some(inside) => Err(format!(
            "{name} holds {}, which tells agents how to work, so it stays the person's. Take the \
other items one by one, or ask the person to do it. Nothing was done.",
            shown(&inside)
        )),
        None if seen > LOOKED_AT_MOST => Err(format!(
            "{name} holds too much to look through. Take a smaller folder. Nothing was done."
        )),
        None => Ok(()),
    }
}

/// A path as it is shown to people and agents. Characters that would change how the rest of it
/// reads are replaced.
pub fn shown(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_control()
                || ignorable(c)
                || matches!(c,
                    '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{2028}' | '\u{2029}'
                    | '\u{2060}'..='\u{2069}' | '\u{3164}' | '\u{e0000}'..='\u{e007f}')
            {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_instructions_are_protected_however_spelled() {
        for path in [
            "/p/AGENTS.md",
            "/p/sub/claude.MD",
            "/p/Skill.md.",
            "/p/CLAUDE~1.MD",
            "/p/.github/workflows/ci.yml",
            "/p/.Cursor/Rules/a.mdc",
            "/p/agents.md:stream",
            "/p/AGENTS\u{200b}.md",
        ] {
            assert!(protected(Path::new(path)).is_some(), "{path}");
        }
        for path in ["/p/readme.md", "/p/.github/issue.md", "/p/agents/notes.md"] {
            assert!(protected(Path::new(path)).is_none(), "{path}");
        }
    }

    #[test]
    fn inside_compares_whole_names() {
        assert!(inside(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(inside(Path::new("/a/b"), Path::new("/a/b")));
        assert!(!inside(Path::new("/a/bc"), Path::new("/a/b")));
        assert!(!inside(Path::new("/a"), Path::new("/a/b")));
    }

    #[test]
    fn parent_steps_are_refused() {
        assert!(resolve(Path::new("/a/../b")).is_err());
    }
}
