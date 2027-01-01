use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};
use rand::{rngs::OsRng, RngCore};
use walkdir::WalkDir;

use crate::{artifacts::write_private, workspace::Workspace};

mod files;
mod registry;
mod validate;
pub use files::*;
use registry::*;
pub use validate::*;
#[cfg(test)]
mod tests;

pub fn root(workspace: &Workspace) -> PathBuf {
    if cfg!(test) {
        return workspace.server.join(".env");
    }
    crate::misty_conf::server_env_dir()
}

pub fn conf_path(workspace: &Workspace) -> PathBuf {
    if cfg!(test) {
        return workspace.server.join("misty.conf");
    }
    crate::misty_conf::path().unwrap_or_else(|| PathBuf::from("~/.misty/misty.conf"))
}

pub fn policy(workspace: &Workspace) -> BTreeMap<String, String> {
    crate::misty_conf::section(&conf_path(workspace), "server")
        .into_iter()
        .collect()
}

pub fn set_policy(workspace: &Workspace, name: &str, value: &str) -> Result<()> {
    crate::misty_conf::write_values(
        &conf_path(workspace),
        "server",
        &[(name, value.to_owned())],
        true,
    )?;
    Ok(())
}

pub fn prepare_policy(
    workspace: &Workspace,
    ask_owner: impl FnOnce() -> Result<Option<String>>,
) -> Result<Vec<String>> {
    let conf = conf_path(workspace);
    let current = policy(workspace);
    let found = names_in_files(workspace)?;
    let old = |name: &str| {
        found
            .iter()
            .rev()
            .find(|(_, key, value)| key == name && !value.trim().is_empty())
            .map(|(_, _, value)| value.trim().to_owned())
    };
    let has = |name: &str| {
        current
            .get(name)
            .is_some_and(|value| !value.trim().is_empty())
    };
    let tunnel = old("MISTY_DEV_API_ORIGIN")
        .and_then(|origin| origin_host(&origin))
        .or_else(|| old("MISTY_DEV_API_TUNNEL_HOSTNAME").map(|host| host.to_lowercase()));
    let mut written = Vec::new();
    if let Some(host) = &tunnel {
        written.extend(crate::misty_conf::write_values(
            &conf,
            "server",
            &[("MISTY_URL", host.clone())],
            true,
        )?);
    }
    let owner = match old("MISTY_OWNER_EMAIL") {
        Some(owner) => Some(owner),
        None if !has("MISTY_OWNER_EMAIL") => ask_owner()?,
        None => None,
    };
    let open_signup = old("MISTY_OPEN_SIGNUP").map(|value| {
        let on = matches!(
            value.to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        );
        (if on { "on" } else { "off" }).to_owned()
    });
    let sender =
        old("MAILJET_FROM_EMAIL").filter(|_| EMAIL_SECRETS.iter().all(|name| old(name).is_some()));
    let mut values: Vec<(&str, String)> = Vec::new();
    if let Some(owner) = owner {
        values.push(("MISTY_OWNER_EMAIL", owner));
    }
    values.push((
        "MISTY_OPEN_SIGNUP",
        open_signup.unwrap_or_else(|| "on".into()),
    ));
    match &sender {
        Some(_) if !has("MISTY_EMAIL") => values.push(("MISTY_EMAIL", "on".into())),
        _ => values.push(("MISTY_EMAIL", "off".into())),
    }
    let special = [
        "MISTY_URL",
        "MISTY_OWNER_EMAIL",
        "MISTY_OPEN_SIGNUP",
        "MISTY_EMAIL",
    ];
    for name in server_names().filter(|name| !special.contains(name)) {
        if let Some(value) = old(name) {
            values.push((name, value));
        }
    }
    if tunnel.is_none() {
        if let Some(host) = old("MISTY_URL") {
            values.push(("MISTY_URL", host));
        }
    }
    for (name, default) in [
        ("MISTY_SIGNUP_LIMITS", "unlimited"),
        ("MISTY_SPACE_LEVELS", "unlimited"),
        ("MISTY_MIN_APP_VERSION", "0.0.0"),
        ("MISTY_HOST_PORT", "8081"),
    ] {
        values.push((name, default.to_owned()));
    }
    written.extend(crate::misty_conf::write_values(
        &conf, "server", &values, false,
    )?);
    if let (Some(from), true) = (&sender, !has("MISTY_EMAIL")) {
        set(workspace, "MISTY_EMAIL_FROM", from)?;
    }
    for (name, default) in DEVELOPMENT_DEFAULTS {
        if old(name).is_none() {
            set(workspace, name, default)?;
        }
    }
    let now = policy(workspace);
    let mut moved: Vec<&str> = server_names()
        .filter(|name| now.contains_key(*name))
        .chain([
            "MISTY_R2_ALLOWED_ORIGINS",
            "MISTY_DEV_API_TUNNEL_HOSTNAME",
            "MISTY_CLOUDFLARE_TUNNEL_NAME",
        ])
        .collect();
    if sender.is_some() {
        moved.push("MAILJET_FROM_EMAIL");
    }
    remove_names(workspace, &moved)?;
    Ok(written)
}

pub fn cli_root(workspace: &Workspace) -> PathBuf {
    if cfg!(test) {
        return workspace.cli.join(".env");
    }
    client_root(workspace)
}

pub fn client_root(workspace: &Workspace) -> PathBuf {
    if cfg!(test) {
        return workspace.misty.join(".env-client");
    }
    crate::misty_conf::data_folder().join(".env").join("client")
}

pub fn client_problems(workspace: &Workspace) -> Result<Vec<String>> {
    let conf = conf_path(workspace);
    let folder = client_root(workspace);
    let mut problems = Vec::new();
    for file in RETIRED_CLIENT_FILES.into_iter().chain(["storage.env"]) {
        let path = folder.join(file);
        if path.exists() {
            problems.push(format!(
                "{} is left over: Misty reaches no cloud storage, so the app's build needs no storage client; delete it",
                path.display()
            ));
        }
    }
    for (name, _) in crate::misty_conf::section(&conf, "client") {
        problems.push(format!(
            "{name} is in {} under [client], which nothing reads now; delete it from misty.conf",
            conf.display()
        ));
    }
    let agents = folder.join("agents.env");
    if agents.exists() {
        problems.push(format!(
            "{} is left over: Misty reads no model keys; delete it",
            agents.display()
        ));
    }
    Ok(problems)
}

pub fn dev_origin(values: &BTreeMap<String, String>) -> Option<String> {
    values
        .get("MISTY_URL")
        .map(|host| host.trim().to_lowercase())
        .filter(|host| !host.is_empty())
        .map(|host| format!("https://{host}"))
}

pub fn origin_host(origin: &str) -> Option<String> {
    url::Url::parse(origin.trim())
        .ok()?
        .host_str()
        .filter(|host| !host.is_empty())
        .map(str::to_lowercase)
}

pub fn settings(workspace: &Workspace) -> Result<BTreeMap<String, String>> {
    let mut values = read(workspace)?;
    for (name, value) in policy(workspace) {
        if is_server_name(&name) {
            values.insert(name, value);
        }
    }
    Ok(values)
}

pub fn init(workspace: &Workspace) -> Result<()> {
    let mut created = 0;
    for spec in FILES {
        let path = root(workspace).join(spec.path);
        if path.exists() {
            require_private_file(&path)?;
            continue;
        }
        let contents = initial_file_contents(*spec);
        if contents.is_empty() {
            continue;
        }
        write_private(&path, contents.as_bytes())?;
        created += 1;
    }
    fs::create_dir_all(root(workspace))?;
    secure_directories(&root(workspace))?;
    init_cli_files(workspace)?;
    println!("Initialized server settings ({created} new files).");
    Ok(())
}

fn initial_file_contents(spec: FileSpec) -> String {
    use base64::Engine;
    if spec.path != "misty.env" {
        return String::new();
    }
    format!(
        "# Generated once; preserve across restarts.\nMISTY_AUTH_SIGNING_KEY={}\n",
        base64::engine::general_purpose::STANDARD.encode(random_hex(32))
    )
}

fn random_hex(byte_count: usize) -> String {
    let mut bytes = vec![0_u8; byte_count];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn read(workspace: &Workspace) -> Result<BTreeMap<String, String>> {
    let base = root(workspace);
    let known_files = FILES
        .iter()
        .map(|spec| base.join(spec.path))
        .chain(LEFTOVER_FILES.iter().map(|(file, _)| base.join(file)))
        .chain(IGNORED_FILES.iter().map(|file| base.join(file)))
        .collect::<BTreeSet<_>>();
    if base.exists() {
        for entry in WalkDir::new(&base).follow_links(false) {
            let entry = entry?;
            if entry.file_type().is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == "env")
                && !known_files.contains(entry.path())
            {
                bail!(
                    "unknown environment file: {}. Nothing reads it; delete it or move it out of this folder",
                    entry.path().display()
                );
            }
        }
    }

    let ownership = ownership()?;
    let mut values = BTreeMap::new();
    for spec in FILES {
        let path = base.join(spec.path);
        if !path.exists() {
            continue;
        }
        require_private_file(&path)?;
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?;
        for item in dotenvy::from_read_iter(contents.as_bytes()) {
            let (name, value) = item.map_err(|_| {
                anyhow::anyhow!("could not parse {} (values omitted)", path.display())
            })?;
            refuse_retired(&name)?;
            if ignored(&name) || removed(&name).is_some() || is_server_name(&name) {
                continue;
            }
            let expected = ownership
                .get(name.as_str())
                .with_context(|| format!("unknown environment variable {name}"))?;
            if *expected != spec.path {
                bail!(
                    "{name} belongs in {expected}, not {}",
                    path.strip_prefix(&base).unwrap_or(&path).display()
                );
            }
            if values.insert(name.clone(), value).is_some() {
                bail!("{name} is defined more than once in the server settings");
            }
        }
    }
    Ok(values)
}

pub fn effective(workspace: &Workspace) -> Result<BTreeMap<String, String>> {
    let mut values = read(workspace)?;
    for name in ownership()?.keys() {
        if let Ok(value) = env::var(name) {
            values.insert((*name).to_owned(), value);
        }
    }
    Ok(values)
}

pub fn apply(workspace: &Workspace) -> Result<()> {
    for (name, value) in read(workspace)? {
        if env::var_os(&name).is_none() {
            env::set_var(name, value);
        }
    }
    Ok(())
}

fn cli_owner(name: &str) -> Result<&'static str> {
    if name.starts_with("TAURI_")
        || name.starts_with("APPLE_")
        || name.starts_with("WINDOWS_")
        || name.starts_with("MISTY_CODESIGN_")
        || name.starts_with("MISTY_NOTARY_")
        || name == "MISTY_RELEASE_WEB_URL"
    {
        return Ok("release.env");
    }
    if name.starts_with("CLOUDFLARE_")
        || name.starts_with("R2_")
        || name.starts_with("MISTY_CLOUDFLARE_")
        || name.starts_with("MISTY_R2_")
    {
        return Ok("cloudflare.env");
    }
    if matches!(
        name,
        "MISTY_ROOT"
            | "MISTY_DEV_SIGNING_IDENTITY"
            | "MISTY_DESKTOP_DEV_PORT"
            | "MISTY_DESKTOP_INITIAL_ROUTE"
            | "MISTY_DEPLOY_HOST"
    ) {
        return Ok("common.env");
    }
    bail!("unknown CLI environment variable {name}")
}

pub(crate) fn removed(name: &str) -> Option<&'static str> {
    REMOVED
        .iter()
        .find(|(removed, _)| *removed == name)
        .map(|(_, reason)| *reason)
}

pub(crate) fn names_in_files(workspace: &Workspace) -> Result<Vec<(String, String, String)>> {
    let base = root(workspace);
    let mut found = Vec::new();
    for file in FILES
        .iter()
        .map(|spec| spec.path)
        .chain(LEFTOVER_FILES.iter().map(|(file, _)| *file))
    {
        let path = base.join(file);
        if !path.is_file() {
            continue;
        }
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?;
        for item in dotenvy::from_read_iter(contents.as_bytes()) {
            let (name, value) = item.map_err(|_| {
                anyhow::anyhow!("could not parse {} (values omitted)", path.display())
            })?;
            found.push((file.to_owned(), name, value));
        }
    }
    Ok(found)
}

pub fn remove_names(workspace: &Workspace, names: &[&str]) -> Result<()> {
    let base = root(workspace);
    for spec in FILES {
        let path = base.join(spec.path);
        if !path.is_file() {
            continue;
        }
        require_private_file(&path)?;
        let contents = fs::read_to_string(&path)?;
        let kept: Vec<&str> = contents
            .lines()
            .filter(|line| {
                line.split_once('=').is_none_or(|(key, _)| {
                    let key = key.trim();
                    !names.contains(&key.strip_prefix("export ").unwrap_or(key).trim())
                })
            })
            .collect();
        if kept.len() != contents.lines().count() {
            write_private(&path, format!("{}\n", kept.join("\n")).as_bytes())?;
        }
    }
    Ok(())
}

fn refuse_retired(name: &str) -> Result<()> {
    if RETIRED.contains(&name) {
        bail!(
            "{name} isn't a server setting: a Misty server holds no model keys or models, and \
             one in production refuses to start (models run on each person's computer); remove it"
        );
    }
    Ok(())
}

fn ownership() -> Result<BTreeMap<&'static str, &'static str>> {
    let mut result = BTreeMap::new();
    for spec in FILES {
        for name in spec.names {
            if let Some(previous) = result.insert(*name, spec.path) {
                bail!(
                    "environment schema assigns {name} to both {previous} and {}",
                    spec.path
                );
            }
        }
    }
    Ok(result)
}

fn need_words(need: Need) -> &'static str {
    match need {
        Need::Always => "required",
        Need::Development => "required in development",
        Need::Production => "required in production",
        Need::Optional => "optional",
    }
}

pub fn describe() -> Result<()> {
    println!("misty.conf [server]");
    for (name, need, hint) in SERVER_SETTINGS {
        println!("  {name} ({}): {hint}", need_words(*need));
    }
    for spec in FILES {
        println!("{}", spec.path);
        for name in spec.names {
            let provider = PROVIDER_SETTINGS
                .iter()
                .find(|(provider, _, _)| provider == name);
            let required = REQUIRED.iter().any(|(required, _)| required == name);
            let note = if let Some((_, need, _)) = provider {
                format!(" ({})", need_words(*need))
            } else if required {
                " (required)".to_owned()
            } else if EMAIL_NAMES.contains(name) {
                " (required while MISTY_EMAIL=on)".to_owned()
            } else if GOOGLE_NAMES.contains(name) {
                " (optional)".to_owned()
            } else {
                String::new()
            };
            println!("  {name}{note}");
        }
    }
    Ok(())
}

#[cfg(test)]
pub fn configure_for_tests(workspace: &Workspace) {
    init(workspace).unwrap();
    crate::server::initialize_development_secrets(workspace).unwrap();
    for (name, value) in [
        ("CLOUDFLARE_API_TOKEN", "fixture-token"),
        ("CLOUDFLARE_TUNNEL_TOKEN", "fixture-tunnel"),
        ("GOOGLE_CLIENT_SECRET", "fixture-google-secret"),
        ("R2_ACCESS_KEY", "fixture-access"),
        ("R2_SECRET_KEY", "fixture-secret"),
    ] {
        set(workspace, name, value).unwrap();
    }
    for (name, value) in [
        ("GOOGLE_CLIENT_ID", "fixture.apps.googleusercontent.com"),
        (
            "R2_ENDPOINT",
            "https://0123456789abcdef0123456789abcdef.r2.cloudflarestorage.com",
        ),
        ("R2_BUCKET", "misty-dev-api-example-com"),
    ]
    .into_iter()
    .chain(DEVELOPMENT_DEFAULTS)
    {
        set(workspace, name, value).unwrap();
    }
    let policy = [
        ("MISTY_URL", "api.example.com"),
        ("MISTY_OWNER_EMAIL", "owner@example.com"),
        ("MISTY_OPEN_SIGNUP", "on"),
        ("MISTY_EMAIL", "off"),
        ("MISTY_SIGNUP_LIMITS", "unlimited"),
        ("MISTY_SPACE_LEVELS", "unlimited"),
        ("MISTY_MIN_APP_VERSION", "0.0.0"),
        ("MISTY_HOST_PORT", "8081"),
    ]
    .into_iter()
    .map(|(name, value)| (name, value.to_owned()))
    .collect::<Vec<_>>();
    crate::misty_conf::write_values(&conf_path(workspace), "server", &policy, true).unwrap();
}
