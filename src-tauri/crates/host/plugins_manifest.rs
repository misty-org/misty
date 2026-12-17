use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::{CommandEntry, KeybindingEntry, PluginCommandDecl, PluginManifest};

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum HerdrActionEntry {
    Name(String),
    Table {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        description: String,
    },
}

impl HerdrActionEntry {
    fn into_command(self) -> Option<CommandEntry> {
        match self {
            Self::Name(raw) => {
                let name = raw.trim().to_owned();
                (!name.is_empty()).then_some(CommandEntry::Name(name))
            }
            Self::Table {
                id,
                name,
                description,
            } => {
                let label = if !id.trim().is_empty() {
                    id.trim().to_owned()
                } else {
                    name.trim().to_owned()
                };
                if label.is_empty() {
                    return None;
                }
                Some(CommandEntry::Detailed(PluginCommandDecl {
                    name: label,
                    description: description.trim().to_owned(),
                }))
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum HerdrNamedEntry {
    Name(String),
    Table {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
    },
}

impl HerdrNamedEntry {
    fn id(self) -> Option<String> {
        let raw = match self {
            Self::Name(s) => s,
            Self::Table { id, name } => {
                if !id.trim().is_empty() {
                    id
                } else {
                    name
                }
            }
        };
        let trimmed = raw.trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum HerdrEventEntry {
    Name(String),
    Table {
        #[serde(default)]
        on: String,
    },
}

impl HerdrEventEntry {
    fn into_event(self) -> Option<String> {
        let raw = match self {
            Self::Name(s) => s,
            Self::Table { on } => on,
        };
        let trimmed = raw.trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct HerdrPluginManifest {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    entry: String,
    #[serde(default)]
    build: Option<toml::Value>,
    #[serde(default)]
    startup: Option<toml::Value>,
    #[serde(default)]
    actions: Vec<HerdrActionEntry>,
    #[serde(default)]
    events: Vec<HerdrEventEntry>,
    #[serde(default)]
    panes: Vec<HerdrNamedEntry>,
    #[serde(default)]
    link_handlers: Vec<HerdrNamedEntry>,
    #[serde(default)]
    keybindings: Vec<KeybindingEntry>,
    #[serde(default = "default_true")]
    enabled: bool,
}

impl HerdrPluginManifest {
    fn into_plugin_manifest(self) -> Result<PluginManifest, &'static str> {
        let id = self.id.trim();
        let name = self.name.trim();
        let version = self.version.trim();
        if id.is_empty() || name.is_empty() || version.is_empty() {
            return Err("herdr-plugin.toml requires non-empty id, name, and version");
        }

        let mut commands: Vec<CommandEntry> = self
            .actions
            .into_iter()
            .filter_map(HerdrActionEntry::into_command)
            .collect();
        for pane in self.panes {
            if let Some(pane_id) = pane.id() {
                commands.push(CommandEntry::Name(format!("pane:{pane_id}")));
            }
        }

        let mut hooks: Vec<String> = self
            .events
            .into_iter()
            .filter_map(HerdrEventEntry::into_event)
            .collect();
        for handler in self.link_handlers {
            if let Some(handler_id) = handler.id() {
                hooks.push(format!("link:{handler_id}"));
            }
        }

        let mut permissions = vec!["herdr:native".to_owned()];
        if is_truthy_toml_section(self.startup.as_ref()) {
            permissions.push("herdr:startup".to_owned());
        }
        if is_truthy_toml_section(self.build.as_ref()) {
            permissions.push("herdr:build".to_owned());
        }

        Ok(PluginManifest {
            name: id.to_owned(),
            version: version.to_owned(),
            description: if self.description.trim().is_empty() {
                name.to_owned()
            } else {
                self.description.trim().to_owned()
            },
            entry: self.entry.trim().to_owned(),
            runtime: Some("herdr-native".to_owned()),
            hooks,
            commands,
            keybindings: self.keybindings,
            permissions,
            settings: HashMap::new(),
            enabled: self.enabled,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
struct MistyWorkerSpec {
    #[serde(default)]
    entry: String,
    #[serde(default)]
    runtime: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum MistyCapabilityEntry {
    Name(String),
    Object {
        kind: String,
    },
}

impl MistyCapabilityEntry {
    fn label(self) -> Option<String> {
        let raw = match self {
            Self::Name(s) => s,
            Self::Object { kind } => kind,
        };
        let trimmed = raw.trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum MistyCommandEntry {
    Name(String),
    Detailed {
        name: String,
        #[serde(default)]
        description: String,
    },
    Orca {
        id: String,
        #[serde(default)]
        title: String,
    },
}

impl MistyCommandEntry {
    fn into_command(self) -> Option<CommandEntry> {
        match self {
            Self::Name(s) => {
                let name = s.trim().to_owned();
                (!name.is_empty()).then_some(CommandEntry::Name(name))
            }
            Self::Detailed { name, description } => {
                let name = name.trim().to_owned();
                (!name.is_empty()).then_some(CommandEntry::Detailed(PluginCommandDecl {
                    name,
                    description: description.trim().to_owned(),
                }))
            }
            Self::Orca { id, title } => {
                let id = id.trim().to_owned();
                (!id.is_empty()).then_some(CommandEntry::Detailed(PluginCommandDecl {
                    name: id,
                    description: title.trim().to_owned(),
                }))
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum MistyHookEntry {
    Name(String),
    Decl {
        event: String,
    },
}

impl MistyHookEntry {
    fn into_event(self) -> Option<String> {
        let raw = match self {
            Self::Name(s) => s,
            Self::Decl { event } => event,
        };
        let trimmed = raw.trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum MistyEventEntry {
    Name(String),
    Decl {
        on: String,
    },
}

impl MistyEventEntry {
    fn into_event(self) -> Option<String> {
        let raw = match self {
            Self::Name(s) => s,
            Self::Decl { on } => on,
        };
        let trimmed = raw.trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
struct MistyContributes {
    #[serde(default)]
    commands: Vec<MistyCommandEntry>,
    #[serde(default)]
    keybindings: Vec<KeybindingEntry>,
    #[serde(default)]
    hooks: Vec<MistyHookEntry>,
    #[serde(default)]
    events: Vec<MistyEventEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MistyExtManifest {
    #[serde(default = "default_manifest_version")]
    manifest_version: u32,
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    execution: Option<String>,
    #[serde(default)]
    entry: String,
    #[serde(default)]
    worker: Option<MistyWorkerSpec>,
    #[serde(default)]
    capabilities: Vec<MistyCapabilityEntry>,
    #[serde(default)]
    contributes: MistyContributes,
    #[serde(default)]
    settings: HashMap<String, Value>,
    #[serde(default = "default_true")]
    enabled: bool,
}

impl MistyExtManifest {
    fn into_plugin_manifest(self) -> Result<PluginManifest, &'static str> {
        if self.manifest_version != 1 {
            return Err("misty-extension.json requires manifestVersion 1");
        }
        let id = self.id.trim();
        let name = self.name.trim();
        let version = self.version.trim();
        if id.is_empty() || name.is_empty() || version.is_empty() {
            return Err("misty-extension.json requires non-empty id, name, and version");
        }

        let (entry, runtime) = match self.worker {
            Some(worker) => (
                if !worker.entry.trim().is_empty() {
                    worker.entry.trim().to_owned()
                } else {
                    self.entry.trim().to_owned()
                },
                worker.runtime.or(self.execution),
            ),
            None => (self.entry.trim().to_owned(), self.execution),
        };

        let permissions = self
            .capabilities
            .into_iter()
            .filter_map(MistyCapabilityEntry::label)
            .collect();

        let mut hooks: Vec<String> = self
            .contributes
            .hooks
            .into_iter()
            .filter_map(MistyHookEntry::into_event)
            .collect();
        hooks.extend(
            self.contributes
                .events
                .into_iter()
                .filter_map(MistyEventEntry::into_event),
        );

        Ok(PluginManifest {
            name: id.to_owned(),
            version: version.to_owned(),
            description: if self.description.trim().is_empty() {
                name.to_owned()
            } else {
                self.description.trim().to_owned()
            },
            entry,
            runtime,
            hooks,
            commands: self
                .contributes
                .commands
                .into_iter()
                .filter_map(MistyCommandEntry::into_command)
                .collect(),
            keybindings: self.contributes.keybindings,
            permissions,
            settings: self.settings,
            enabled: self.enabled,
        })
    }
}

fn default_true() -> bool {
    true
}

fn default_manifest_version() -> u32 {
    1
}

fn is_truthy_toml_section(value: Option<&toml::Value>) -> bool {
    match value {
        None => false,
        Some(toml::Value::Boolean(b)) => *b,
        Some(toml::Value::String(s)) => !s.trim().is_empty(),
        Some(toml::Value::Array(items)) => !items.is_empty(),
        Some(toml::Value::Table(map)) => !map.is_empty(),
        Some(_) => true,
    }
}

pub(super) fn read_manifest_in_dir(dir: &Path) -> Option<(PathBuf, PluginManifest)> {
    let misty_path = dir.join("misty-extension.json");
    if let Ok(bytes) = std::fs::read(&misty_path) {
        match serde_json::from_slice::<MistyExtManifest>(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|m| m.into_plugin_manifest().map_err(str::to_owned))
        {
            Ok(manifest) => return Some((misty_path, manifest)),
            Err(error) => {
                tracing::warn!(
                    path = %misty_path.display(),
                    %error,
                    "skipping invalid misty-extension.json"
                );
                return None;
            }
        }
    }

    let json_path = dir.join("plugin.json");
    if let Ok(bytes) = std::fs::read(&json_path) {
        match serde_json::from_slice::<PluginManifest>(&bytes) {
            Ok(manifest) => return Some((json_path, manifest)),
            Err(error) => {
                tracing::warn!(path = %json_path.display(), %error, "skipping invalid plugin.json");
                return None;
            }
        }
    }

    let herdr_path = dir.join("herdr-plugin.toml");
    if let Ok(text) = std::fs::read_to_string(&herdr_path) {
        match toml::from_str::<HerdrPluginManifest>(&text)
            .map_err(|e| e.to_string())
            .and_then(|m| m.into_plugin_manifest().map_err(str::to_owned))
        {
            Ok(manifest) => return Some((herdr_path, manifest)),
            Err(error) => {
                tracing::warn!(
                    path = %herdr_path.display(),
                    %error,
                    "skipping invalid herdr-plugin.toml"
                );
                return None;
            }
        }
    }

    let toml_path = dir.join("plugin.toml");
    if let Ok(text) = std::fs::read_to_string(&toml_path) {
        match toml::from_str::<PluginManifest>(&text) {
            Ok(manifest) => return Some((toml_path, manifest)),
            Err(error) => {
                tracing::warn!(path = %toml_path.display(), %error, "skipping invalid plugin.toml");
                return None;
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::super::Plugins;

    #[test]
    fn discovers_herdr_plugin_toml_and_misty_extension_json_and_skips_invalid() {
        let temp = tempfile::tempdir().unwrap();
        let misty_root = temp.path().join("misty-plugins");
        let herdr_root = temp.path().join("herdr-plugins");
        let state_path = temp.path().join("plugins_state.json");

        let herdr_dir = herdr_root.join("git-panel");
        std::fs::create_dir_all(&herdr_dir).unwrap();
        std::fs::write(
            herdr_dir.join("herdr-plugin.toml"),
            r#"
id = "herdr.git-panel"
name = "Git Panel"
version = "0.4.0"
description = "Terminal git panel"
build = "cargo build --release"
startup = true
events = ["terminal.state"]

[[actions]]
id = "git.refresh"
description = "Refresh git status"

[[panes]]
id = "status"

[[link_handlers]]
id = "pr-link"
"#,
        )
        .unwrap();

        let invalid_herdr = herdr_root.join("missing-id");
        std::fs::create_dir_all(&invalid_herdr).unwrap();
        std::fs::write(
            invalid_herdr.join("herdr-plugin.toml"),
            r#"
id = ""
name = "Broken"
version = "1.0.0"
"#,
        )
        .unwrap();

        let misty_dir = misty_root.join("native-ext");
        std::fs::create_dir_all(&misty_dir).unwrap();
        std::fs::write(
            misty_dir.join("misty-extension.json"),
            r#"{
                "manifestVersion": 1,
                "id": "acme.native-ext",
                "name": "Native Ext",
                "version": "1.1.0",
                "description": "Misty extension v1",
                "execution": "declarative",
                "capabilities": [{ "kind": "settings:own" }],
                "contributes": {
                    "commands": [{ "name": "acme.ping", "description": "Ping" }]
                }
            }"#,
        )
        .unwrap();

        let loader = Plugins::with_roots(
            vec![
                ("misty".into(), misty_root.clone()),
                ("herdr".into(), herdr_root.clone()),
            ],
            state_path.clone(),
        );
        let list = loader.list();
        assert_eq!(list.len(), 2);

        let native = list.iter().find(|p| p.name == "acme.native-ext").unwrap();
        assert_eq!(native.version, "1.1.0");
        assert_eq!(native.runtime.as_deref(), Some("declarative"));
        assert_eq!(native.permissions, vec!["settings:own"]);
        assert_eq!(native.commands, vec!["acme.ping"]);

        let herdr = list.iter().find(|p| p.name == "herdr.git-panel").unwrap();
        assert_eq!(herdr.source, "herdr");
        assert_eq!(herdr.runtime.as_deref(), Some("herdr-native"));
        assert_eq!(herdr.commands, vec!["git.refresh", "pane:status"]);
        assert_eq!(herdr.hooks, vec!["terminal.state", "link:pr-link"]);
        assert_eq!(
            herdr.permissions,
            vec!["herdr:native", "herdr:startup", "herdr:build"]
        );

        let toggled = loader.toggle("herdr.git-panel", false).unwrap();
        assert!(!toggled.iter().find(|p| p.name == "herdr.git-panel").unwrap().enabled);

        let reloaded = Plugins::with_roots(
            vec![("misty".into(), misty_root), ("herdr".into(), herdr_root)],
            state_path,
        );
        assert!(
            !reloaded
                .list()
                .iter()
                .find(|p| p.name == "herdr.git-panel")
                .unwrap()
                .enabled
        );
    }

    #[test]
    fn parses_upstream_herdr_table_syntax_and_orca_style_misty_commands() {
        let temp = tempfile::tempdir().unwrap();
        let misty_root = temp.path().join("misty-plugins");
        let herdr_root = temp.path().join("herdr-plugins");
        let state_path = temp.path().join("plugins_state.json");

        let herdr_dir = herdr_root.join("upstream-herdr");
        std::fs::create_dir_all(&herdr_dir).unwrap();
        std::fs::write(
            herdr_dir.join("herdr-plugin.toml"),
            r#"
id = "herdr.upstream"
name = "Upstream Herdr"
version = "0.2.0"

[[build]]
command = ["cargo", "build"]

[[startup]]
command = ["./start.sh"]

[[actions]]
id = "sync"
title = "Sync"
command = ["./sync.sh"]

[[events]]
on = "terminal.state"
command = ["./hook.sh"]
"#,
        )
        .unwrap();

        let misty_dir = misty_root.join("orca-cmd-ext");
        std::fs::create_dir_all(&misty_dir).unwrap();
        std::fs::write(
            misty_dir.join("misty-extension.json"),
            r#"{
                "manifestVersion": 1,
                "id": "acme.orca-cmd",
                "name": "Orca Cmd",
                "version": "1.0.0",
                "execution": "declarative",
                "contributes": {
                    "commands": [{ "id": "go", "title": "Go" }]
                }
            }"#,
        )
        .unwrap();

        #[cfg(unix)]
        {
            let target_dir = temp.path().join("outside-plugin");
            std::fs::create_dir_all(&target_dir).unwrap();
            std::fs::write(
                target_dir.join("plugin.json"),
                r#"{"name":"symlinked","version":"1.0.0"}"#,
            )
            .unwrap();
            std::os::unix::fs::symlink(&target_dir, misty_root.join("linked-plugin")).unwrap();
        }

        let loader = Plugins::with_roots(
            vec![("misty".into(), misty_root), ("herdr".into(), herdr_root)],
            state_path,
        );
        let list = loader.list();
        assert_eq!(list.len(), 2);

        let herdr = list.iter().find(|p| p.name == "herdr.upstream").unwrap();
        assert_eq!(herdr.commands, vec!["sync"]);
        assert_eq!(herdr.hooks, vec!["terminal.state"]);
        assert_eq!(
            herdr.permissions,
            vec!["herdr:native", "herdr:startup", "herdr:build"]
        );

        let misty = list.iter().find(|p| p.name == "acme.orca-cmd").unwrap();
        assert_eq!(misty.commands, vec!["go"]);
    }
}
