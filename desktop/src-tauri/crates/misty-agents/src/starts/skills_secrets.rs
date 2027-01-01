use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::Duration;
use zeroize::Zeroizing;

pub fn is_op_reference(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.starts_with("op://") && trimmed.split('/').count() >= 5
}

pub static OP_REFERENCE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"^op://[A-Za-z0-9._-](?:[A-Za-z0-9 ._-]*[A-Za-z0-9._-])?(?:/[A-Za-z0-9._-](?:[A-Za-z0-9 ._-]*[A-Za-z0-9._-])?){2,3}(?:\?[a-z-]+=[A-Za-z0-9_-]+)?$").expect("1Password reference pattern")
});

pub fn checked_reference(value: &str) -> bool {
    value.len() <= 1024
        && OP_REFERENCE.is_match(value)
        && !value
            .split('?')
            .next()
            .unwrap_or_default()
            .split('/')
            .any(|s| matches!(s, "." | ".."))
}

pub const OP_FAILURE: &str = "The 1Password CLI couldn’t read the reference.";

pub fn op_args(reference: &str) -> [&str; 4] {
    ["--cache=false", "read", "--no-newline", reference]
}

pub fn resolve_op_reference(reference: &str) -> Result<String, String> {
    let trimmed = reference.trim();
    if !checked_reference(trimmed) {
        return Err("Invalid 1Password reference (expected op://vault/item/field).".into());
    }
    let mut child = Command::new("op")
        .args(op_args(trimmed))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| OP_FAILURE.to_owned())?;
    let stdout = child.stdout.take().ok_or_else(|| OP_FAILURE.to_owned())?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Read as _;
        let mut buf = Zeroizing::new(Vec::new());
        let max_size: u64 = 64 * 1024;
        let res = stdout.take(max_size + 1).read_to_end(&mut buf).map(|_| buf);
        let _ = tx.send(res);
    });
    let bytes = match rx.recv_timeout(Duration::from_secs(45)) {
        Ok(Ok(buf)) if buf.len() <= 64 * 1024 => buf,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(OP_FAILURE.into());
        }
    };
    let status = child.wait().map_err(|_| OP_FAILURE.to_owned())?;
    if !status.success() {
        return Err(OP_FAILURE.into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| OP_FAILURE.to_owned())?;
    Ok(text.to_owned())
}

/// Resolves any `op://vault/item/field` references inside `value` (either as the
/// entire string or embedded such as `Bearer op://vault/item/token`).
/// Returns `(resolved_string, warnings)` so launch never fails if `op` is
/// missing or signed out.
pub fn resolve_op_string_with<F>(value: &str, mut resolver: F) -> (String, Vec<String>)
where
    F: FnMut(&str) -> Result<String, String>,
{
    if !value.contains("op://") {
        return (value.to_owned(), Vec::new());
    }
    let trimmed = value.trim();
    // A complete reference may include spaces in its vault, item, section
    // or field. Preserve older embedded forms in the token scanner below.
    let (prefix, reference) = trimmed
        .strip_prefix("Bearer ")
        .map_or(("", trimmed), |reference| ("Bearer ", reference));
    if checked_reference(reference) {
        return match resolver(reference) {
            Ok(secret) => (format!("{prefix}{secret}"), Vec::new()),
            Err(_) => (value.to_owned(), vec![OP_FAILURE.into()]),
        };
    }
    if is_op_reference(trimmed) && !trimmed.contains(char::is_whitespace) {
        return match resolver(trimmed) {
            Ok(secret) => (secret, Vec::new()),
            Err(_) => (value.to_owned(), vec![OP_FAILURE.into()]),
        };
    }
    let mut out = String::with_capacity(value.len());
    let mut warnings = Vec::new();
    let mut rest = value;
    while let Some(pos) = rest.find("op://") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';'))
            .unwrap_or(after.len());
        let token = &after[..end];
        if is_op_reference(token) {
            match resolver(token) {
                Ok(secret) => out.push_str(&secret),
                Err(_) => {
                    warnings.push(OP_FAILURE.into());
                    out.push_str(token);
                }
            }
        } else {
            out.push_str(token);
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    (out, warnings)
}

pub fn resolve_server_secrets_with<F>(
    server: &mut serde_json::Value,
    resolver: &mut F,
) -> Vec<String>
where
    F: FnMut(&str) -> Result<String, String>,
{
    let mut warnings = Vec::new();
    for section in ["env", "headers"] {
        let Some(map) = server
            .get_mut(section)
            .and_then(serde_json::Value::as_object_mut)
        else {
            continue;
        };
        for (key, val) in map.iter_mut() {
            let Some(raw) = val.as_str() else {
                continue;
            };
            if !raw.contains("op://") {
                continue;
            }
            let (resolved, errs) = resolve_op_string_with(raw, |r| resolver(r));
            if errs.is_empty() {
                *val = serde_json::Value::String(resolved);
            } else {
                for err in errs {
                    warnings.push(format!("{section}.{key}: {err}"));
                }
            }
        }
    }
    warnings
}

pub async fn resolve_servers_secrets(servers: &mut Option<serde_json::Value>) {
    let Some(mut map) = servers
        .as_ref()
        .and_then(serde_json::Value::as_object)
        .cloned()
    else {
        return;
    };
    let has_op = map.values().any(|server| {
        ["env", "headers"].iter().any(|section| {
            server
                .get(*section)
                .and_then(serde_json::Value::as_object)
                .is_some_and(|entries| {
                    entries
                        .values()
                        .filter_map(serde_json::Value::as_str)
                        .any(|v| v.contains("op://"))
                })
        })
    });
    if !has_op {
        return;
    }
    let resolved = tokio::task::spawn_blocking(move || {
        for (name, server) in map.iter_mut() {
            let warnings = resolve_server_secrets_with(server, &mut resolve_op_reference);
            for warning in warnings {
                eprintln!("[mcp] 1Password secret resolution skipped for {name} ({warning})");
            }
        }
        serde_json::Value::Object(map)
    })
    .await;
    if let Ok(value) = resolved {
        *servers = Some(value);
    }
}
