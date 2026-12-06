//! What an engine offers the composer's `/` and `$` menus: its slash commands and its skills,
//! read from the files the engine itself reads (`~/.claude/commands`, a project's
//! `.claude/skills`, `~/.codex/prompts`, Codex plugin skills and the like). Only names, one-line
//! descriptions and argument hints are returned; the engine reads the files itself when the
//! command or skill is used.
//!
//! The folders, the front matter parsing and the discovery rules (namespaced command names,
//! README skipped, category folders, Codex `.system` and plugin skills) follow desktop-cc-gui's
//! slash_commands.rs.
//!
//! Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
//! See NOTICE.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    pub name: String,
    pub description: String,
    pub source: &'static str,
    pub insert: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub argument_hint: Option<String>,
    pub runs: super::slash::Runs,
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub commands: Vec<CatalogItem>,
    pub skills: Vec<CatalogItem>,
}

fn description_of(text: &str) -> String {
    let (_, description, _) = parse_command_frontmatter(text);
    if let Some(description) = description {
        return clip(&description);
    }
    let mut lines = text.lines();
    let mut first_text = None;
    if text.starts_with("---") {
        lines.next();
        for line in lines.by_ref() {
            if line.trim() == "---" {
                break;
            }
        }
    }
    for line in lines {
        let line = line.trim().trim_start_matches('#').trim();
        if !line.is_empty() {
            first_text = Some(line);
            break;
        }
    }
    clip(first_text.unwrap_or(""))
}

fn clip(text: &str) -> String {
    let text: String = text.chars().take(140).collect();
    text
}

fn read_head(path: &Path) -> String {
    use std::io::Read;
    let mut text = String::new();
    if let Ok(file) = file_access::fs::File::open(path) {
        let _ = file.take(16 * 1024).read_to_string(&mut text);
    }
    text
}

pub(crate) fn sanitize_meta_value(value: &str) -> Option<String> {
    let mut val = value.trim().to_string();
    if val.len() >= 2 {
        let bytes = val.as_bytes();
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            val = val[1..val.len().saturating_sub(1)].to_string();
        }
    }
    let trimmed = val.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub(crate) fn parse_meta_line(
    line: &str,
    description: &mut Option<String>,
    argument_hint: &mut Option<String>,
) {
    let Some((key, value)) = line.split_once(':') else {
        return;
    };
    let key = key.trim().to_ascii_lowercase();
    let value = sanitize_meta_value(value);
    match key.as_str() {
        "description" => {
            if let Some(value) = value {
                *description = Some(value);
            }
        }
        "argument-hint" | "argument_hint" | "argumenthint" => {
            if let Some(value) = value {
                *argument_hint = Some(value);
            }
        }
        _ => {}
    }
}

fn parse_command_frontmatter(content: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut segments = content.split_inclusive('\n').peekable();
    let Some(first_segment) = segments.next() else {
        return (None, None, None);
    };
    if first_segment.trim_end_matches(['\r', '\n']).trim() != "---" {
        return (None, None, None);
    }
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut argument_hint: Option<String> = None;
    while let Some(segment) = segments.next() {
        let line = segment.trim_end_matches(['\r', '\n']);
        let trimmed = line.trim();
        if trimmed == "---" {
            return (name, description, argument_hint);
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let raw_val = value.trim();
            if key == "name" {
                if let Some(value) = sanitize_meta_value(raw_val) {
                    name = Some(value);
                }
                continue;
            } else if key == "description"
                && matches!(raw_val, ">" | "|" | ">+" | ">-" | "|+" | "|-")
            {
                let mut collected: Vec<String> = Vec::new();
                while let Some(peeked) = segments.peek() {
                    let peek_line = peeked.trim_end_matches(['\r', '\n']);
                    let peek_trimmed = peek_line.trim();
                    if peek_trimmed == "---" {
                        break;
                    }
                    if peek_trimmed.is_empty() {
                        segments.next();
                        continue;
                    }
                    if peek_line.starts_with(' ') || peek_line.starts_with('\t') {
                        collected.push(peek_trimmed.to_string());
                        segments.next();
                    } else {
                        break;
                    }
                }
                if !collected.is_empty() {
                    let separator = if raw_val.starts_with('|') { "\n" } else { " " };
                    description = Some(collected.join(separator));
                }
                continue;
            }
        }
        parse_meta_line(trimmed, &mut description, &mut argument_hint);
    }
    (None, None, None)
}

fn derive_command_name(path: &Path, root: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let mut parts: Vec<String> = relative
        .components()
        .filter_map(|component| component.as_os_str().to_str().map(str::to_string))
        .collect();
    let file_name = parts.pop()?;
    let stem = Path::new(&file_name)
        .file_stem()
        .and_then(|value| value.to_str())?;
    if stem.eq_ignore_ascii_case("readme") {
        return None;
    }
    parts.push(stem.to_string());
    Some(parts.join(":"))
}

fn toml_description(text: &str) -> String {
    if let Ok(table) = text.parse::<toml::Table>() {
        return table
            .get("description")
            .and_then(toml::Value::as_str)
            .map(|description| clip(&description.split_whitespace().collect::<Vec<_>>().join(" ")))
            .unwrap_or_default();
    }
    text.lines()
        .find_map(|line| {
            let rest = line.trim().strip_prefix("description")?.trim_start();
            let value = rest.strip_prefix('=')?.trim();
            let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let inner = value[1..].split(quote).next()?;
            Some(clip(inner))
        })
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
struct Found {
    name: String,
    description: String,
    argument_hint: Option<String>,
    source: &'static str,
    path: Option<PathBuf>,
}

fn discover_commands_in(dir: &Path, root: &Path, source: &'static str) -> Vec<Found> {
    let mut out = Vec::new();
    let Ok(entries) = file_access::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if file_access::fs::is_dir(&path) {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            out.extend(discover_commands_in(&path, root, source));
            continue;
        }
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase);
        let content = match extension.as_deref() {
            Some("md") => read_head(&path),
            Some("toml") => {
                let text = read_head(&path);
                let found = derive_command_name(&path, root).filter(|name| !name.is_empty());
                if let Some(name) = found {
                    out.push(Found {
                        name,
                        description: toml_description(&text),
                        argument_hint: None,
                        source,
                        path: Some(path.clone()),
                    });
                }
                continue;
            }
            _ => continue,
        };
        let (name, _, argument_hint) = parse_command_frontmatter(&content);
        let Some(resolved) = name.or_else(|| derive_command_name(&path, root)) else {
            continue;
        };
        let normalized = resolved.trim().trim_start_matches('/').to_string();
        if normalized.is_empty() {
            continue;
        }
        out.push(Found {
            name: normalized,
            description: description_of(&content),
            argument_hint,
            source,
            path: Some(path.clone()),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn discover_skills_in(dir: &Path, source: &'static str) -> Vec<Found> {
    let mut out = Vec::new();
    discover_skills_in_internal(dir, source, 0, &mut out);
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn discover_skills_in_internal(
    dir: &Path,
    source: &'static str,
    depth: usize,
    out: &mut Vec<Found>,
) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = file_access::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !file_access::fs::is_dir(&path) {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if (file_name.starts_with('.') && file_name != ".system")
            || file_name == "node_modules"
            || file_name == "target"
        {
            continue;
        }
        let manifest = ["SKILL.md", "skill.md"]
            .iter()
            .map(|name| path.join(name))
            .find(|candidate| file_access::fs::is_file(candidate));
        match manifest {
            Some(manifest) => {
                let content = read_head(&manifest);
                let (name, _, _) = parse_command_frontmatter(&content);
                let resolved = name.unwrap_or_else(|| file_name.to_string());
                let normalized = resolved.trim().trim_start_matches('/').to_string();
                if normalized.is_empty() {
                    continue;
                }
                out.push(Found {
                    name: normalized,
                    description: description_of(&content),
                    argument_hint: None,
                    source,
                    path: Some(manifest.clone()),
                });
            }
            None => discover_skills_in_internal(&path, source, depth + 1, out),
        }
    }
}

pub(crate) fn codex_plugin_skills_dirs(codex_home: &Path) -> Vec<(PathBuf, &'static str)> {
    let cache = codex_home.join("plugins").join("cache");
    let mut out: Vec<(PathBuf, &'static str)> = Vec::new();
    let mut stack = vec![(cache, 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > 8 {
            continue;
        }
        let Ok(entries) = file_access::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !file_access::fs::is_dir(&path) {
                continue;
            }
            if entry.file_name() == "skills" {
                out.push((path, "plugin"));
            } else {
                stack.push((path, depth + 1));
            }
        }
    }
    out.sort();
    out
}

fn plugin_parts(root: &Path, leaf: &str, most_depth: usize) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > most_depth {
            continue;
        }
        let Ok(entries) = file_access::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !file_access::fs::is_dir(&path) {
                continue;
            }
            if entry.file_name() == leaf {
                if let Some(plugin) = plugin_name_of(&dir) {
                    out.push((path, plugin));
                }
            } else if !entry.file_name().to_string_lossy().starts_with('.') {
                stack.push((path, depth + 1));
            }
        }
    }
    out.sort();
    out
}

fn plugin_name_of(folder: &Path) -> Option<String> {
    for manifest in [
        &[".claude-plugin", "plugin.json"][..],
        &[".codex-plugin", "plugin.json"],
        &[".grok-plugin", "plugin.json"],
        &[".antigravity-plugin", "plugin.json"],
        &["plugin.json"],
    ] {
        let text = read_head(&join(folder, manifest));
        if let Some(name) = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|value| value.get("name")?.as_str().map(str::to_owned))
            .filter(|name| !name.trim().is_empty())
        {
            return Some(name);
        }
    }
    let mut parts = folder
        .components()
        .rev()
        .filter_map(|part| part.as_os_str().to_str());
    let last = parts.next()?;
    let name = if last == "local" || last.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        parts.next()?
    } else {
        last
    };
    let name = name
        .rsplit_once('-')
        .filter(|(_, hash)| hash.len() == 8 && hash.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|(name, _)| name)
        .unwrap_or(name);
    Some(name.to_owned())
}

fn claude_plugin_folders(claude_home: &Path) -> Vec<PathBuf> {
    let text = read_head(&claude_home.join("plugins").join("installed_plugins.json"));
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let Some(plugins) = value.get("plugins").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    plugins
        .values()
        .filter_map(serde_json::Value::as_array)
        .flatten()
        .filter_map(|install| install.get("installPath")?.as_str().map(PathBuf::from))
        .filter(|path| file_access::fs::is_dir(path))
        .collect()
}

fn plugin_found(roots: &[(PathBuf, String)], skills: bool) -> Vec<Found> {
    let mut out = Vec::new();
    for (dir, plugin) in roots {
        let found = if skills {
            discover_skills_in(dir, "plugin")
        } else {
            discover_commands_in(dir, dir, "plugin")
        };
        out.extend(found.into_iter().map(|mut one| {
            one.name = format!("{plugin}:{}", one.name);
            one
        }));
    }
    out
}

fn from_plugin_folders(folders: &[PathBuf], leaf: &str) -> Vec<(PathBuf, String)> {
    folders
        .iter()
        .filter_map(|folder| {
            let dir = folder.join(leaf);
            file_access::fs::is_dir(&dir)
                .then(|| plugin_name_of(folder).map(|plugin| (dir, plugin)))
                .flatten()
        })
        .collect()
}

const SHARED_WORKSPACE_COMMAND_SUBPATHS: &[&[&str]] = &[
    &[".agents", "commands"],
    &[".agent", "commands"],
    &[".commands"],
    &["commands"],
];

const SHARED_WORKSPACE_SKILL_SUBPATHS: &[&[&str]] = &[
    &[".agents", "skills"],
    &[".skills"],
    &["skills"],
    &[".agent", "skills"],
    &[".cursor", "skills"],
    &[".github", "skills"],
];

struct Folders {
    list: Vec<(PathBuf, &'static str)>,
    seen: HashSet<PathBuf>,
}

impl Folders {
    fn new() -> Self {
        Self {
            list: Vec::new(),
            seen: HashSet::new(),
        }
    }

    fn add(&mut self, dir: PathBuf, source: &'static str) {
        if !file_access::fs::is_dir(&dir) {
            return;
        }
        let canonical = file_access::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if self.seen.insert(canonical) {
            self.list.push((dir, source));
        }
    }

    fn add_under(&mut self, base: &Path, subpaths: &[&[&str]], source: &'static str) {
        for parts in subpaths {
            self.add(join(base, parts), source);
        }
    }
}

fn join(base: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

fn commands_from(folders: Folders) -> Vec<Found> {
    let mut found = Vec::new();
    for (dir, source) in &folders.list {
        found.extend(discover_commands_in(dir, dir, source));
    }
    found
}

fn skills_from(folders: Folders) -> Vec<Found> {
    let mut found = Vec::new();
    for (dir, source) in &folders.list {
        found.extend(discover_skills_in(dir, source));
    }
    found
}

fn items(found: Vec<Found>, prefix: &str) -> Vec<CatalogItem> {
    found
        .into_iter()
        .map(|found| CatalogItem {
            insert: format!("{prefix}{} ", found.name),
            name: found.name,
            description: found.description,
            source: found.source,
            argument_hint: found.argument_hint,
            runs: super::slash::Runs::Turn,
            path: found.path,
        })
        .collect()
}

fn builtin(names: &[(&str, &str)], prefix: &str) -> Vec<CatalogItem> {
    names
        .iter()
        .map(|(name, description)| CatalogItem {
            name: (*name).into(),
            description: (*description).into(),
            source: "builtin",
            insert: format!("{prefix}{name} "),
            argument_hint: None,
            runs: super::slash::Runs::Turn,
            path: None,
        })
        .collect()
}

fn unique(mut items: Vec<CatalogItem>) -> Vec<CatalogItem> {
    let rank = |source: &str| match source {
        "project" => 0,
        "user" => 1,
        _ => 2,
    };
    items.sort_by_key(|item| rank(item.source));
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.name.to_ascii_lowercase()));
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

pub fn catalog_for(engine: &str, home: &Path, project: Option<&Path>) -> Catalog {
    let mut catalog = Catalog::default();
    let env_home = |key: &str, default: &[&str]| -> PathBuf {
        match std::env::var_os(key).filter(|value| !value.is_empty()) {
            Some(value) => PathBuf::from(value),
            None => join(home, default),
        }
    };
    match engine {
        "claude" => {
            let claude_home = env_home("CLAUDE_CONFIG_DIR", &[".claude"]);
            catalog.commands = builtin(
                &[
                    (
                        "compact",
                        "Summarize the conversation so far to free context",
                    ),
                    ("context", "Show what is using the context window"),
                    ("cost", "Show this session's token use"),
                    ("init", "Write a CLAUDE.md that describes this project"),
                    ("code-review", "Review the current changes"),
                    (
                        "security-review",
                        "Check the current changes for security problems",
                    ),
                ],
                "/",
            );
            let mut commands = Folders::new();
            let mut skills = Folders::new();
            if let Some(project) = project {
                commands.add(join(project, &[".claude", "commands"]), "project");
                skills.add(join(project, &[".claude", "skills"]), "project");
            }
            commands.add(claude_home.join("commands"), "user");
            skills.add(claude_home.join("skills"), "user");
            let plugins = claude_plugin_folders(&claude_home);
            let mut found_commands = commands_from(commands);
            found_commands.extend(plugin_found(
                &from_plugin_folders(&plugins, "commands"),
                false,
            ));
            let mut found_skills = skills_from(skills);
            found_skills.extend(plugin_found(&from_plugin_folders(&plugins, "skills"), true));
            catalog.commands.extend(items(found_commands, "/"));
            catalog.skills.extend(items(found_skills, "/"));
        }
        "codex" => {
            let codex_home = env_home("CODEX_HOME", &[".codex"]);
            let mut prompts = Folders::new();
            prompts.add(codex_home.join("prompts"), "user");
            catalog
                .commands
                .extend(items(commands_from(prompts), "/prompts:"));
            let mut commands = Folders::new();
            let mut skills = Folders::new();
            if let Some(project) = project {
                commands.add_under(
                    project,
                    &[&[".codex", "commands"], &[".agents", "commands"]],
                    "project",
                );
                skills.add_under(
                    project,
                    &[&[".agents", "skills"], &[".codex", "skills"]],
                    "project",
                );
            }
            commands.add(codex_home.join("commands"), "user");
            commands.add(join(home, &[".agents", "commands"]), "user");
            skills.add(codex_home.join("skills"), "user");
            skills.add(join(home, &[".agents", "skills"]), "user");
            let mut found_skills = skills_from(skills);
            found_skills.extend(plugin_found(
                &plugin_parts(&codex_home.join("plugins").join("cache"), "skills", 4),
                true,
            ));
            catalog.commands.extend(items(commands_from(commands), "/"));
            catalog.skills.extend(items(found_skills, "$"));
        }
        "grok" => {
            let grok_home = env_home("GROK_HOME", &[".grok"]);
            let claude_home = env_home("CLAUDE_CONFIG_DIR", &[".claude"]);
            let mut commands = Folders::new();
            let mut skills = Folders::new();
            if let Some(project) = project {
                commands.add_under(
                    project,
                    &[&[".claude", "commands"], &[".cursor", "commands"]],
                    "project",
                );
                skills.add_under(
                    project,
                    &[
                        &[".grok", "skills"],
                        &[".claude", "skills"],
                        &[".cursor", "skills"],
                    ],
                    "project",
                );
            }
            commands.add(claude_home.join("commands"), "user");
            commands.add(join(home, &[".cursor", "commands"]), "user");
            skills.add(grok_home.join("skills"), "user");
            skills.add(claude_home.join("skills"), "user");
            skills.add(join(home, &[".cursor", "skills"]), "user");
            let installed = grok_home.join("installed-plugins");
            let mut found_commands = commands_from(commands);
            found_commands.extend(plugin_found(
                &plugin_parts(&installed, "commands", 1),
                false,
            ));
            let mut found_skills = skills_from(skills);
            found_skills.extend(plugin_found(&plugin_parts(&installed, "skills", 1), true));
            catalog.commands.extend(items(found_commands, "/"));
            catalog.skills.extend(items(found_skills, "/"));
        }
        "agy" => {
            let gemini = join(home, &[".gemini"]);
            let mut skills = Folders::new();
            if let Some(project) = project {
                skills.add(join(project, &[".agents", "skills"]), "project");
            }
            skills.add(join(&gemini, &["config", "skills"]), "user");
            skills.add(join(&gemini, &["antigravity-cli", "skills"]), "user");
            skills.add(join(&gemini, &["skills"]), "user");
            let mut found_skills = skills_from(skills);
            found_skills.extend(plugin_found(
                &plugin_parts(&join(&gemini, &["config", "plugins"]), "skills", 1),
                true,
            ));
            if let Some(project) = project {
                found_skills.extend(plugin_found(
                    &plugin_parts(&join(project, &[".agents", "plugins"]), "skills", 1),
                    true,
                ));
            }
            catalog.skills.extend(items(found_skills, "/"));
        }
        _ => {
            let mut commands = Folders::new();
            let mut skills = Folders::new();
            if let Some(project) = project {
                commands.add_under(project, SHARED_WORKSPACE_COMMAND_SUBPATHS, "project");
                skills.add_under(project, SHARED_WORKSPACE_SKILL_SUBPATHS, "project");
            }
            skills.add(join(home, &[".agents", "skills"]), "user");
            catalog.commands.extend(items(commands_from(commands), "/"));
            catalog.skills.extend(items(skills_from(skills), "/"));
        }
    }
    with_report(&mut catalog, engine, project);
    with_ports(&mut catalog, engine);
    catalog.commands = unique(catalog.commands);
    catalog.skills = unique(catalog.skills);
    catalog
}

fn with_ports(catalog: &mut Catalog, engine: &str) {
    for command in super::slash::commands(engine) {
        let out_of_turn = command.runs == super::slash::Runs::Misty;
        if out_of_turn {
            catalog
                .commands
                .retain(|item| item.source != "builtin" || item.name != command.name);
        } else if catalog
            .commands
            .iter()
            .any(|item| item.name.eq_ignore_ascii_case(command.name))
        {
            continue;
        }
        catalog.commands.push(CatalogItem {
            name: command.name.into(),
            description: command.description.into(),
            source: "builtin",
            insert: format!("/{} ", command.name),
            argument_hint: command.argument_hint.map(Into::into),
            runs: command.runs,
            path: None,
        });
    }
}

const KNOWN_DESCRIPTIONS: &[(&str, &str)] = &[
    (
        "compact",
        "Summarize the conversation so far to free context",
    ),
    ("context", "Show what is using the context window"),
    ("cost", "Show this session's token use"),
    ("usage", "Show this session's token use"),
    ("init", "Write a file that describes this project"),
    (
        "security-review",
        "Check the current changes for security problems",
    ),
    ("release-notes", "Show what changed in this version"),
    ("rename", "Rename the current conversation"),
    ("recap", "Generate a one-line session recap now"),
];

fn with_report(catalog: &mut Catalog, engine: &str, project: Option<&Path>) {
    let report = super::reported::report_in(engine, project);
    let from_report = |named: super::reported::Named, prefix: &str| CatalogItem {
        insert: format!("{prefix}{} ", named.name),
        description: if named.description.is_empty() {
            KNOWN_DESCRIPTIONS
                .iter()
                .find(|(name, _)| *name == named.name)
                .map(|(_, description)| (*description).to_owned())
                .unwrap_or_default()
        } else {
            named.description
        },
        name: named.name,
        source: "builtin",
        argument_hint: named.argument_hint,
        runs: super::slash::Runs::Turn,
        path: None,
    };
    if let Some(commands) = report.commands {
        catalog.commands.retain(|item| item.source != "builtin");
        catalog
            .commands
            .extend(commands.into_iter().map(|named| from_report(named, "/")));
    }
    if let Some(skills) = report.skills {
        let prefix = if engine == "codex" { "$" } else { "/" };
        catalog
            .skills
            .extend(skills.into_iter().map(|named| from_report(named, prefix)));
    }
}

pub fn codex_skills_named(
    prompt: &str,
    home: &Path,
    project: Option<&Path>,
) -> Vec<(String, PathBuf)> {
    let wanted: Vec<&str> = prompt
        .split(|c: char| c.is_whitespace())
        .filter_map(|word| word.strip_prefix('$'))
        .map(|word| word.trim_end_matches(|c: char| matches!(c, ',' | '.' | ';' | ')' | '!' | '?')))
        .filter(|word| !word.is_empty())
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let catalog = catalog_for("codex", home, project);
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for name in wanted {
        let Some(path) = catalog
            .skills
            .iter()
            .find(|skill| skill.name == name)
            .and_then(|skill| skill.path.clone())
        else {
            continue;
        };
        if !out.iter().any(|(known, _)| known == name) {
            out.push((name.to_owned(), path));
        }
    }
    out
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
