use serde::Deserialize;
use std::time::Duration;

use super::{person_window, McpError, MISTY_SERVER_NAME};
use crate::config::engine_runs::run_ok;

const ADD_LIMIT: Duration = Duration::from_secs(60);
// The CLI may replace a same-named server. Serialize the final inventory check
// with configuration writes from other Misty windows.
static WRITING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const ENGINES: &[&str] = &[
    "claude", "codex", "grok", "agy", "opencode", "cursor", "kiro", "pi", "muse", "fx",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", tag = "transport")]
pub enum McpAddTarget {
    #[serde(rename = "stdio")]
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
    },
    #[serde(rename = "http")]
    Http { url: String },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAddRequest {
    pub engine: String,
    pub name: String,
    pub target: McpAddTarget,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub if_absent: bool,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !name.starts_with('-')
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !key.starts_with('-')
}

#[tauri::command]
pub async fn engine_mcp_add(
    webview: tauri::Webview,
    request: McpAddRequest,
) -> Result<(), McpError> {
    person_window(&webview)?;
    add_server(request).await
}

pub async fn add_server(request: McpAddRequest) -> Result<(), McpError> {
    let (engine, args) = add_command(&request)?;
    let _write = WRITING
        .try_lock()
        .map_err(|_| McpError::conflict("A server configuration is being edited."))?;
    if request.if_absent {
        let name = request.name.trim().to_owned();
        super::blocking(move || {
            let available = super::inventory(None)
                .engines
                .into_iter()
                .find(|item| {
                    item.id == engine
                        && item.available
                        && item.support == "native"
                        && !item.sources.is_empty()
                })
                .ok_or_else(|| McpError::invalid("The selected CLI is unavailable."))?;
            check_new_server(
                &name,
                !available.config.errors.is_empty(),
                available
                    .config
                    .entries
                    .iter()
                    .map(|entry| entry.name.as_str()),
            )
        })
        .await?;
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_ok(engine, &refs, ADD_LIMIT)
        .await
        .map(|_| ())
        .map_err(|message| McpError::new("engine", message))
}

fn check_new_server<'a>(
    name: &str,
    errors: bool,
    mut existing: impl Iterator<Item = &'a str>,
) -> Result<(), McpError> {
    if errors
        || name.eq_ignore_ascii_case(MISTY_SERVER_NAME)
        || existing.any(|item| item.eq_ignore_ascii_case(name))
    {
        return Err(McpError::conflict(
            "Can't verify a free server name in this CLI.",
        ));
    }
    Ok(())
}

fn add_command(request: &McpAddRequest) -> Result<(&'static str, Vec<String>), McpError> {
    let engine = ENGINES
        .iter()
        .copied()
        .find(|known| *known == request.engine.trim())
        .ok_or_else(|| McpError::invalid("This engine can't add servers from Misty."))?;
    let name = request.name.trim();
    if !valid_name(name) {
        return Err(McpError::invalid(
            "Use letters, numbers, - and _ for the name, up to 64.",
        ));
    }
    if name == MISTY_SERVER_NAME {
        return Err(McpError::invalid("Misty's own server is managed by Misty."));
    }
    if request.env.iter().any(|(key, _)| !valid_key(key))
        || request.headers.iter().any(|(key, _)| !valid_key(key))
    {
        return Err(McpError::invalid(
            "A variable or header name has characters it can't use.",
        ));
    }

    let env: Vec<String> = request
        .env
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let headers: Vec<String> = request
        .headers
        .iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect();
    let mut args: Vec<String> = vec!["mcp".into(), "add".into()];
    match (engine, &request.target) {
        ("claude", target) => {
            let scope = match request.scope.as_deref() {
                Some("local") => "local",
                _ => "user",
            };
            args.extend(["--scope".into(), scope.into()]);
            for pair in &env {
                args.extend(["--env".into(), pair.clone()]);
            }
            match target {
                McpAddTarget::Stdio {
                    command,
                    args: rest,
                } => {
                    if command.trim().is_empty() {
                        return Err(McpError::invalid("The server needs a command."));
                    }
                    args.extend([
                        "--transport".into(),
                        "stdio".into(),
                        name.into(),
                        "--".into(),
                    ]);
                    args.push(command.trim().into());
                    args.extend(rest.iter().cloned());
                }
                McpAddTarget::Http { url } => {
                    if !(url.starts_with("https://") || url.starts_with("http://")) {
                        return Err(McpError::invalid("The address must start with https://."));
                    }
                    for header in &headers {
                        args.extend(["--header".into(), header.clone()]);
                    }
                    args.extend([
                        "--transport".into(),
                        "http".into(),
                        name.into(),
                        url.clone(),
                    ]);
                }
            }
        }
        ("grok" | "agy", target) => {
            if engine == "grok" {
                args.extend(["--scope".into(), "user".into()]);
            }
            for pair in &env {
                args.extend(["--env".into(), pair.clone()]);
            }
            match target {
                McpAddTarget::Stdio {
                    command,
                    args: rest,
                } => {
                    if command.trim().is_empty() {
                        return Err(McpError::invalid("The server needs a command."));
                    }
                    args.push(name.into());
                    args.push("--".into());
                    args.push(command.trim().into());
                    args.extend(rest.iter().cloned());
                }
                McpAddTarget::Http { url } => {
                    if !(url.starts_with("https://") || url.starts_with("http://")) {
                        return Err(McpError::invalid("The address must start with https://."));
                    }
                    for header in &headers {
                        args.extend(["--header".into(), header.clone()]);
                    }
                    let kind = if engine == "grok" {
                        "--transport"
                    } else {
                        "--type"
                    };
                    args.extend([kind.into(), "http".into(), name.into(), url.clone()]);
                }
            }
        }
        (
            _,
            McpAddTarget::Stdio {
                command,
                args: rest,
            },
        ) => {
            if command.trim().is_empty() {
                return Err(McpError::invalid("The server needs a command."));
            }
            args.push(name.into());
            for pair in &env {
                args.extend(["--env".into(), pair.clone()]);
            }
            args.push("--".into());
            args.push(command.trim().into());
            args.extend(rest.iter().cloned());
        }
        (_, McpAddTarget::Http { url }) => {
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err(McpError::invalid("The address must start with https://."));
            }
            if !headers.is_empty() {
                return Err(McpError::invalid(
                    "Codex takes no headers here; use its config.",
                ));
            }
            args.extend([name.into(), "--url".into(), url.clone()]);
        }
    }
    Ok((engine, args))
}

#[tauri::command]
pub async fn engine_mcp_remove(
    webview: tauri::Webview,
    engine: String,
    name: String,
) -> Result<(), McpError> {
    person_window(&webview)?;
    remove_server(&engine, &name).await
}

pub async fn remove_server(engine: &str, name: &str) -> Result<(), McpError> {
    let (engine, args) = remove_command(engine, name)?;
    let _write = WRITING
        .try_lock()
        .map_err(|_| McpError::conflict("A server configuration is being edited."))?;
    run_ok(engine, &args, ADD_LIMIT)
        .await
        .map(|_| ())
        .map_err(|message| McpError::new("engine", message))
}

fn remove_command<'a>(
    engine: &str,
    name: &'a str,
) -> Result<(&'static str, Vec<&'a str>), McpError> {
    let engine = ENGINES
        .iter()
        .copied()
        .find(|known| *known == engine.trim())
        .ok_or_else(|| McpError::invalid("This engine can't remove servers from Misty."))?;
    let name = name.trim();
    if !valid_name(name) {
        return Err(McpError::invalid("That isn't a server Misty added."));
    }
    if name == MISTY_SERVER_NAME {
        return Err(McpError::invalid("Misty's own server is managed by Misty."));
    }
    let args: Vec<&str> = match engine {
        "claude" => vec!["mcp", "remove", "--scope", "user", name],
        "grok" => vec!["mcp", "remove", "--scope", "user", name],
        _ => vec!["mcp", "remove", name],
    };
    Ok((engine, args))
}

#[cfg(test)]
#[path = "add_tests.rs"]
mod tests;
