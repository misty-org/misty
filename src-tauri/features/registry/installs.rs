use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use super::bundles::{read_inside, unpacked};
use super::files::{blob, RegistryFile};
use crate::app::runtime::MistyRuntime;
use crate::engine_config::marketplace::{self, InstallOutcome};

const MARKETPLACE: &str = "misty-registry";
const NATIVE: &[&str] = &["claude", "codex", "grok", "agy"];
const BY_MARKETPLACE: &[&str] = &["claude", "codex"];
const MAX_SAMPLE_BYTES: u64 = 4 << 20;
const MAX_TEXT_BYTES: u64 = 512 << 10;

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only a profile's window can do this.".into())
    }
}

fn store<R: tauri::Runtime>(app: &AppHandle<R>) -> database::store::Store {
    app.state::<MistyRuntime>().environment.store()
}

fn home() -> Result<PathBuf, String> {
    file_access::paths::misty_home_dir().ok_or_else(|| "Misty has no data folder.".to_owned())
}

fn plain(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 120
        && !part.starts_with(['-', '.'])
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    engine: String,
    how: String,
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default)]
    parts: Vec<String>,
    #[serde(default)]
    plugin: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRecord {
    kind: String,
    id: String,
    digest: String,
    name: String,
    placed: Vec<Placed>,
    installed_at: i64,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn record<R: tauri::Runtime>(
    app: &AppHandle<R>,
    kind: &str,
    id: &str,
    digest: &str,
    name: &str,
    placed: &[Placed],
) -> Result<(), String> {
    let placed = serde_json::to_string(&json!({ "name": name, "placed": placed }))
        .map_err(|error| error.to_string())?;
    store(app)
        .connect()
        .and_then(|connection| {
            connection.execute(
                "INSERT OR REPLACE INTO registry_installs(kind, id, digest, placed, installed_at) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![kind, id, digest, placed, now()],
            )
        })
        .map(drop)
        .map_err(|error| error.to_string())
}

fn records<R: tauri::Runtime>(app: &AppHandle<R>) -> Result<Vec<InstallRecord>, String> {
    let connection = store(app).connect().map_err(|error| error.to_string())?;
    let mut statement = connection
        .prepare("SELECT kind, id, digest, placed, installed_at FROM registry_installs")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .map(|(kind, id, digest, placed, installed_at)| {
            let body: Value = serde_json::from_str(&placed).unwrap_or(Value::Null);
            InstallRecord {
                kind,
                id,
                digest,
                name: body
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                placed: body
                    .get("placed")
                    .cloned()
                    .and_then(|value| serde_json::from_value(value).ok())
                    .unwrap_or_default(),
                installed_at,
            }
        })
        .collect();
    Ok(rows)
}

fn forget<R: tauri::Runtime>(app: &AppHandle<R>, kind: &str, id: &str) -> Result<(), String> {
    store(app)
        .connect()
        .and_then(|connection| {
            connection.execute(
                "DELETE FROM registry_installs WHERE kind = ?1 AND id = ?2",
                params![kind, id],
            )
        })
        .map(drop)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn registry_installs(app: AppHandle) -> Result<Vec<InstallRecord>, String> {
    records(&app)
}

fn marketplace_dir() -> Result<PathBuf, String> {
    let own = home()?.join("registry-plugins");
    let Some(shared) = file_access::paths::misty_shared_dir("registry-plugins") else {
        return Ok(own);
    };
    if !file_access::fs::exists(&shared) && file_access::fs::is_dir(&own) {
        if let Some(parent) = shared.parent() {
            file_access::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        if file_access::fs::rename(&own, &shared).is_err() {
            copy_tree(&own, &shared).map_err(|error| error.to_string())?;
        }
        link_back(&shared, &own);
    }
    Ok(shared)
}

#[cfg(unix)]
fn link_back(to: &Path, from: &Path) {
    if !file_access::fs::exists(from) {
        let _ = std::os::unix::fs::symlink(to, from);
    }
}

#[cfg(windows)]
fn link_back(to: &Path, from: &Path) {
    if !file_access::fs::exists(from) {
        let _ = std::os::windows::fs::symlink_dir(to, from);
    }
}

const MANIFESTS: &[&[&str]] = &[
    &[".claude-plugin", "plugin.json"],
    &[".codex-plugin", "plugin.json"],
    &[".antigravity-plugin", "plugin.json"],
    &[".grok-plugin", "plugin.json"],
    &["plugin.json"],
];

fn read_json(path: &Path) -> Option<Value> {
    file_access::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(Value::is_object)
}

fn manifest_of(folder: &Path) -> Value {
    MANIFESTS
        .iter()
        .find_map(|parts| {
            read_json(
                &parts
                    .iter()
                    .fold(folder.to_path_buf(), |path, part| path.join(part)),
            )
        })
        .unwrap_or(Value::Null)
}

const ENGINE_PARTS: &[(&str, &[&str])] = &[
    ("claude", &["skills", "commands", "agents", "hooks", "mcp"]),
    ("codex", &["skills", "mcp", "apps", "hooks"]),
    (
        "grok",
        &["skills", "commands", "agents", "hooks", "mcp", "lsp"],
    ),
    ("agy", &["skills", "agents", "rules", "mcp", "hooks"]),
];

fn parts_in(folder: &Path) -> Vec<&'static str> {
    let has = |name: &str| file_access::fs::exists(folder.join(name));
    let mut parts = Vec::new();
    if has("skills") {
        parts.push("skills");
    }
    if has("commands") {
        parts.push("commands");
    }
    if has("agents") {
        parts.push("agents");
    }
    if has("rules") {
        parts.push("rules");
    }
    if has("hooks") || has("hooks.json") {
        parts.push("hooks");
    }
    if has(".mcp.json") || has("mcp_config.json") {
        parts.push("mcp");
    }
    if has(".app.json") {
        parts.push("apps");
    }
    if has(".lsp.json") {
        parts.push("lsp");
    }
    parts
}

fn parts_for(engine: &str, folder: &Path) -> Vec<String> {
    let takes = ENGINE_PARTS
        .iter()
        .find(|(known, _)| *known == engine)
        .map(|(_, parts)| *parts)
        .unwrap_or(&[]);
    parts_in(folder)
        .into_iter()
        .filter(|part| takes.contains(part))
        .map(str::to_string)
        .collect()
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        file_access::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    file_access::fs::write(
        path,
        serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

fn own_manifest(manifest: &Value, name: &str, extra: &[(&str, Value)]) -> Value {
    let mut out = serde_json::Map::new();
    out.insert("name".into(), json!(name));
    for key in [
        "version",
        "description",
        "author",
        "homepage",
        "repository",
        "license",
        "keywords",
    ] {
        if let Some(value) = manifest.get(key).filter(|value| !value.is_null()) {
            out.insert(key.into(), value.clone());
        }
    }
    for (key, value) in extra {
        out.insert((*key).into(), value.clone());
    }
    Value::Object(out)
}

fn write_engine_manifests(mine: &Path, manifest: &Value, name: &str) -> Result<(), String> {
    let codex = mine.join(".codex-plugin").join("plugin.json");
    if !file_access::fs::exists(&codex) {
        let mut extra = Vec::new();
        if file_access::fs::is_dir(mine.join("skills")) {
            extra.push(("skills", json!("./skills/")));
        }
        if file_access::fs::is_file(mine.join(".mcp.json")) {
            extra.push(("mcpServers", json!("./.mcp.json")));
        }
        if file_access::fs::is_file(mine.join(".app.json")) {
            extra.push(("apps", json!("./.app.json")));
        }
        write_json(&codex, &own_manifest(manifest, name, &extra))?;
    }
    let agy = mine.join(".antigravity-plugin").join("plugin.json");
    if !file_access::fs::exists(&agy) && !file_access::fs::exists(mine.join("plugin.json")) {
        write_json(&agy, &own_manifest(manifest, name, &[]))?;
    }
    let agy_mcp = mine.join("mcp_config.json");
    if !file_access::fs::exists(&agy_mcp) {
        if let Some(servers) = read_json(&mine.join(".mcp.json")).and_then(|mcp| {
            mcp.get("mcpServers")
                .cloned()
                .or_else(|| Some(mcp.clone()))
                .filter(Value::is_object)
        }) {
            let mut converted = serde_json::Map::new();
            for (server, config) in servers.as_object().into_iter().flatten() {
                let mut config = config.clone();
                if let Some(fields) = config.as_object_mut() {
                    if let Some(url) = fields.remove("url") {
                        fields.insert("serverUrl".into(), url);
                    }
                    fields.remove("type");
                }
                converted.insert(server.clone(), config);
            }
            write_json(&agy_mcp, &json!({ "mcpServers": converted }))?;
        }
    }
    Ok(())
}

fn write_marketplace(root: &Path) -> Result<(), String> {
    let mut plugins = Vec::new();
    if let Ok(entries) = file_access::fs::read_dir(root.join("plugins")) {
        let mut folders: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect();
        folders.sort();
        for folder in folders {
            let manifest = manifest_of(&folder);
            let Some(name) = manifest.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(dir) = folder.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            plugins.push(json!({
                "name": name,
                "source": format!("./plugins/{dir}"),
                "description": manifest.get("description").cloned().unwrap_or(Value::Null),
            }));
        }
    }
    let catalog = json!({ "name": MARKETPLACE, "owner": { "name": "Misty" }, "plugins": plugins });
    file_access::fs::create_dir_all(root.join(".claude-plugin"))
        .map_err(|error| error.to_string())?;
    file_access::fs::write(
        root.join(".claude-plugin").join("marketplace.json"),
        serde_json::to_vec_pretty(&catalog).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    file_access::fs::create_dir_all(to)?;
    for entry in file_access::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() && entry.file_name() != ".misty-unpacked" {
            file_access::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

const COMPONENTS: &[&str] = &[
    ".claude-plugin",
    ".codex-plugin",
    "skills",
    "commands",
    "agents",
    "hooks",
    "hooks.json",
    ".mcp.json",
];

fn relative(path: &str) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for part in Path::new(path).components() {
        match part {
            std::path::Component::Normal(name) => clean.push(name),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    Some(clean)
}

fn skill_folders(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
        if file_access::fs::is_file(dir.join("SKILL.md")) {
            found.push(dir.to_path_buf());
            return;
        }
        if depth == 0 {
            return;
        }
        let mut children: Vec<PathBuf> = file_access::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        !matches!(
                            name,
                            ".git" | ".claude-plugin" | ".codex-plugin" | "node_modules"
                        )
                    })
            })
            .collect();
        children.sort();
        for child in children {
            walk(&child, depth - 1, found);
        }
    }
    let mut found = Vec::new();
    walk(dir, 4, &mut found);
    found
}

fn skill_name(folder: &Path, fallback: &str) -> String {
    file_access::fs::read_to_string(folder.join("SKILL.md"))
        .ok()
        .and_then(|text| {
            let front = text.strip_prefix("---")?.split("\n---").next()?.to_string();
            front.lines().find_map(|line| {
                let value = line
                    .trim()
                    .strip_prefix("name:")?
                    .trim()
                    .trim_matches(['"', '\'']);
                plain(value).then(|| value.to_string())
            })
        })
        .unwrap_or_else(|| fallback.to_string())
}

fn gather_skills(mine: &Path, manifest: &mut Value, fallback: &str) -> std::io::Result<bool> {
    let skills = mine.join("skills");
    let declared: Vec<String> = match manifest.get("skills") {
        Some(Value::String(one)) => vec![one.clone()],
        Some(Value::Array(many)) => many
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    };
    if declared.is_empty() && file_access::fs::is_dir(&skills) {
        return Ok(false);
    }
    let mut folders: Vec<PathBuf> = if declared.is_empty() {
        skill_folders(mine)
    } else {
        declared
            .iter()
            .filter_map(|path| relative(path))
            .map(|path| mine.join(path))
            .filter(|path| file_access::fs::is_dir(path))
            .flat_map(|path| skill_folders(&path))
            .collect()
    };
    folders.sort_by_key(|folder| folder == mine);
    folders.dedup();
    if folders.is_empty() {
        return Ok(false);
    }
    for folder in folders {
        if folder.parent() == Some(skills.as_path()) {
            continue;
        }
        if folder == mine {
            let target = skills.join(skill_name(mine, fallback));
            if file_access::fs::exists(&target) {
                continue;
            }
            file_access::fs::create_dir_all(&target)?;
            for entry in file_access::fs::read_dir(mine)?.filter_map(Result::ok) {
                let file_name = entry.file_name();
                if file_name
                    .to_str()
                    .is_some_and(|name| COMPONENTS.contains(&name))
                {
                    continue;
                }
                file_access::fs::rename(entry.path(), target.join(file_name))?;
            }
            continue;
        }
        let own = folder
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| plain(name))
            .map(str::to_string);
        let target = skills.join(own.unwrap_or_else(|| skill_name(&folder, fallback)));
        if !file_access::fs::exists(&target) {
            file_access::fs::create_dir_all(&skills)?;
            file_access::fs::rename(&folder, &target)?;
        }
    }
    if let Some(fields) = manifest.as_object_mut() {
        fields.remove("skills");
    }
    Ok(true)
}

fn engine_name(engine: &str) -> Option<&'static str> {
    NATIVE.iter().copied().find(|known| *known == engine)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRequest {
    id: String,
    #[serde(default)]
    description: String,
    repo: String,
    commit: String,
    path: String,
    bundle: RegistryFile,
    #[serde(default)]
    native: Vec<String>,
    #[serde(default)]
    skill_targets: Vec<String>,
    #[serde(default)]
    accept: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "result")]
pub enum PluginOutcome {
    Installed {
        placed: Vec<Placed>,
    },
    ConfirmCommand {
        engine: String,
        command: marketplace::ShownCommand,
    },
}

#[tauri::command]
pub async fn registry_plugin_install(
    webview: tauri::Webview,
    app: AppHandle,
    request: PluginRequest,
) -> Result<PluginOutcome, String> {
    person_window(&webview)?;
    let (name, outcome) = place_plugin(&request).await?;
    if let PluginOutcome::Installed { placed } = &outcome {
        record(
            &app,
            "plugins",
            &request.id,
            &request.bundle.sha256,
            &name,
            placed,
        )?;
    }
    Ok(outcome)
}

async fn place_plugin(request: &PluginRequest) -> Result<(String, PluginOutcome), String> {
    if !plain(&request.id) {
        return Err("That isn't a plugin Misty can install.".into());
    }
    let folder = unpacked(&request.bundle).await?;
    let mut manifest = manifest_of(&folder);
    let name = manifest
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| plain(name))
        .map(str::to_string)
        .unwrap_or_else(|| request.id.clone());
    let root = marketplace_dir()?;
    let mine = root.join("plugins").join(&request.id);
    let _ = file_access::fs::remove_dir_all(&mine);
    copy_tree(&folder, &mine).map_err(|error| error.to_string())?;
    let fallback = request
        .path
        .rsplit('/')
        .find(|part| plain(part))
        .unwrap_or(&name)
        .to_string();
    let gathered =
        gather_skills(&mine, &mut manifest, &fallback).map_err(|error| error.to_string())?;
    if manifest.is_null() || gathered {
        if manifest.is_null() {
            manifest = json!({ "name": name, "description": request.description });
        }
        file_access::fs::create_dir_all(mine.join(".claude-plugin"))
            .map_err(|error| error.to_string())?;
        file_access::fs::write(
            mine.join(".claude-plugin").join("plugin.json"),
            serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
    }
    write_engine_manifests(&mine, &manifest, &name)?;
    write_marketplace(&root)?;
    let source = root.to_string_lossy().into_owned();
    let qualified = format!("{name}@{MARKETPLACE}");
    let folder_text = mine.to_string_lossy().into_owned();
    let mut placed = Vec::new();
    for engine in request
        .native
        .iter()
        .filter_map(|engine| engine_name(engine))
    {
        let parts = parts_for(engine, &mine);
        if BY_MARKETPLACE.contains(&engine) {
            if marketplace::add_source(engine, &source).await.is_err() {
                let refresh = if engine == "claude" {
                    "update"
                } else {
                    "upgrade"
                };
                let _ = marketplace::run_ok(
                    engine,
                    &["plugin", "marketplace", refresh, MARKETPLACE],
                    std::time::Duration::from_secs(60),
                )
                .await;
            }
            match marketplace::install(engine, &qualified, request.accept.clone()).await? {
                InstallOutcome::Installed => {}
                InstallOutcome::ConfirmCommand { command } => {
                    return Ok((
                        name,
                        PluginOutcome::ConfirmCommand {
                            engine: engine.into(),
                            command,
                        },
                    ));
                }
            }
        } else {
            let args: Vec<&str> = match engine {
                "grok" => vec!["plugin", "install", "--trust", "--", folder_text.as_str()],
                _ => vec!["plugin", "install", "--", folder_text.as_str()],
            };
            marketplace::run_ok(engine, &args, std::time::Duration::from_secs(300)).await?;
        }
        placed.push(Placed {
            engine: engine.into(),
            how: "plugin".into(),
            skills: Vec::new(),
            parts,
            plugin: Some(name.clone()),
        });
    }
    if !request.skill_targets.is_empty() {
        let mut skills = Vec::new();
        if let Ok(entries) = file_access::fs::read_dir(mine.join("skills")) {
            for entry in entries.filter_map(Result::ok) {
                let skill = entry.path();
                if !file_access::fs::is_file(skill.join("SKILL.md")) {
                    continue;
                }
                let Some(dir) = skill
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_string)
                else {
                    continue;
                };
                let (owner, repo) = request.repo.split_once('/').unwrap_or(("", ""));
                let input = json!({
                    "name": dir,
                    "description": "",
                    "directory": format!("{}/skills/{dir}", request.path.trim_matches('/')).trim_start_matches("./").trim_start_matches('/'),
                    "repoOwner": owner,
                    "repoName": repo,
                    "repoBranch": request.commit,
                });
                let installed = crate::engine_config::skills_hub::install_from_folder(
                    skill,
                    input,
                    request.skill_targets.clone(),
                )
                .await?;
                if let Some(id) = installed.pointer("/skill/id").and_then(Value::as_str) {
                    skills.push(id.to_string());
                }
            }
        }
        for target in &request.skill_targets {
            placed.push(Placed {
                engine: target.clone(),
                how: "skills".into(),
                skills: skills.clone(),
                parts: vec!["skills".into()],
                plugin: None,
            });
        }
    }
    Ok((name, PluginOutcome::Installed { placed }))
}

#[tauri::command]
pub async fn registry_plugin_remove(
    webview: tauri::Webview,
    app: AppHandle,
    id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let Some(found) = records(&app)?
        .into_iter()
        .find(|one| one.kind == "plugins" && one.id == id)
    else {
        return Ok(());
    };
    unplace_plugin(&id, &found.name, &found.placed).await?;
    forget(&app, "plugins", &id)
}

async fn unplace_plugin(id: &str, name: &str, placed: &[Placed]) -> Result<(), String> {
    let qualified = format!("{name}@{MARKETPLACE}");
    let mut skills = std::collections::BTreeSet::new();
    for one in placed {
        if one.how == "plugin" {
            if let Some(engine) = engine_name(&one.engine) {
                let own = one.plugin.as_deref().unwrap_or(name);
                let _ = match engine {
                    "grok" => marketplace::run_ok(
                        engine,
                        &["plugin", "uninstall", "--confirm", "--", own],
                        std::time::Duration::from_secs(120),
                    )
                    .await
                    .map(drop),
                    "agy" => marketplace::run_ok(
                        engine,
                        &["plugin", "uninstall", "--", own],
                        std::time::Duration::from_secs(120),
                    )
                    .await
                    .map(drop),
                    _ => marketplace::remove(engine, &qualified).await,
                };
            }
        }
        skills.extend(one.skills.iter().cloned());
    }
    for skill in skills {
        let _ = crate::engine_config::skills_hub::uninstall(&skill);
    }
    let root = marketplace_dir()?;
    if plain(id) {
        let _ = file_access::fs::remove_dir_all(root.join("plugins").join(id));
    }
    write_marketplace(&root)
}

#[tauri::command]
pub async fn registry_bundle_text(
    bundle: RegistryFile,
    path: Option<String>,
) -> Result<String, String> {
    let folder = unpacked(&bundle).await?;
    let path = match path.filter(|path| !path.is_empty()) {
        Some(path) => path,
        None => file_access::fs::read_dir(&folder)
            .map_err(|error| error.to_string())?
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.to_lowercase().ends_with(".md"))
            .min()
            .ok_or_else(|| "The bundle holds no Markdown.".to_string())?,
    };
    read_inside(&folder, &path, MAX_TEXT_BYTES)
}

#[tauri::command]
pub async fn registry_sample(file: RegistryFile) -> Result<tauri::ipc::Response, String> {
    blob(&file, MAX_SAMPLE_BYTES)
        .await
        .map(tauri::ipc::Response::new)
}

fn env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
}

fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedLaunch {
    command: String,
    args: Vec<String>,
}

#[tauri::command]
pub fn registry_mcp_keys(
    webview: tauri::Webview,
    server: String,
    values: Vec<(String, String)>,
) -> Result<Option<KeyedLaunch>, String> {
    person_window(&webview)?;
    let file = write_mcp_keys(&server, &values)?;
    if file.is_empty() {
        return Ok(None);
    }
    let program = crate::app::workers::program()?;
    Ok(Some(KeyedLaunch {
        command: program.to_string_lossy().into_owned(),
        args: vec!["env".into(), file],
    }))
}

fn write_mcp_keys(server: &str, values: &[(String, String)]) -> Result<String, String> {
    if !plain(server)
        || values
            .iter()
            .any(|(name, value)| !env_name(name) || value.contains('\0'))
    {
        return Err("Those keys can't be kept.".into());
    }
    let folder = file_access::paths::misty_root_dir()
        .ok_or_else(|| "Misty has no data folder.".to_owned())?
        .join(".env")
        .join("client")
        .join("mcp");
    let file = folder.join(format!("{server}.env"));
    if values.is_empty() {
        if file_access::fs::exists(&file) {
            file_access::fs::remove_file(&file).map_err(|error| error.to_string())?;
        }
        return Ok(String::new());
    }
    file_access::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let text: String = values
        .iter()
        .map(|(name, value)| format!("{name}={}\n", quoted(value)))
        .collect();
    file_access::fs::write(&file, text).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file_access::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700));
        file_access::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))
            .map_err(|error| error.to_string())?;
    }
    Ok(file.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "installs_tests.rs"]
mod installs_tests;

#[cfg(test)]
#[path = "installs_flow_tests.rs"]
mod installs_flow_tests;

#[cfg(test)]
#[path = "installs_registry_tests.rs"]
mod tests;
