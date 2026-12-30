//! User-facing CLI commands for Misty:
//! - `misty link-phone [--json]`
//! - `misty host doctor [--json]` / `misty host logs [--lines N] [--json]`
//! - `misty data init|migrate|recover|cleanup [path] [--json]`
//! - `misty worktree list|create|remove [--repo <path>] [--branch <name>] [--json]`
//! - `misty comments list|add|resolve [--repo <path>] [--file <path>] [--body <text>] [--id <id>] [--json]`
//! - `misty accounts list|current [--json]` / `misty profiles list [--json]`
//! - `misty start|list|resume|follow|hand-over`, the owner's chats (`chats`)

pub(crate) mod chats;

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use misty_core::clock::now_ms_u64 as now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

fn misty_dir() -> Result<PathBuf, String> {
    misty_core::protocol::paths::misty_root()
        .ok_or_else(|| "Could not locate Misty home folder.".to_owned())
}

fn pointer_file() -> Result<PathBuf, String> {
    let default_root = misty_core::protocol::paths::default_misty_root()
        .ok_or_else(|| "Could not locate Misty home folder.".to_owned())?;
    Ok(default_root.join("data_root.json"))
}

fn resolve_abs_path(raw: &Path) -> Result<PathBuf, String> {
    if raw.as_os_str().is_empty() {
        return Err("Path cannot be empty.".into());
    }
    if raw.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Path cannot contain `..` segments.".into());
    }
    let abs = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("Could not resolve current directory: {e}"))?
            .join(raw)
    };
    if abs.exists() {
        return fs::canonicalize(&abs)
            .map_err(|e| format!("Could not resolve {}: {e}", abs.display()));
    }
    let mut cursor = abs.as_path();
    let mut missing = Vec::new();
    while !cursor.exists() {
        let Some(name) = cursor.file_name() else {
            return Ok(abs);
        };
        missing.push(name.to_os_string());
        let Some(parent) = cursor.parent() else {
            return Ok(abs);
        };
        cursor = parent;
    }
    let mut base = fs::canonicalize(cursor)
        .map_err(|e| format!("Could not resolve {}: {e}", cursor.display()))?;
    for part in missing.into_iter().rev() {
        base.push(part);
    }
    Ok(base)
}

fn positional_args(args: &[String], value_flags: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if value_flags.iter().any(|f| arg == f) {
            i += 2;
            continue;
        }
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        out.push(arg.clone());
        i += 1;
    }
    out
}

fn scan_host_account_records(root: &Path) -> Vec<(String, PathBuf, Value)> {
    let mut found = Vec::new();
    let mut seen_paths = BTreeSet::new();

    let host_dir = root
        .join("shared")
        .join(misty_core::protocol::paths::HOST_FOLDER);
    if let Ok(entries) = fs::read_dir(&host_dir) {
        for entry in entries.flatten() {
            let channel = entry.file_name().to_string_lossy().into_owned();
            let rec = entry.path().join("computer.json");
            if let Ok(raw) = fs::read_to_string(&rec) {
                if let Ok(mut val) = serde_json::from_str::<Value>(&raw) {
                    if let Some(obj) = val.as_object_mut() {
                        obj.entry("channel").or_insert_with(|| json!(channel));
                    }
                    seen_paths.insert(rec.clone());
                    found.push((channel, rec, val));
                }
            }
        }
    }
    // Also check legacy top-level `<root>/*/computer.json` if any exist.
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let rec = entry.path().join("computer.json");
            if seen_paths.contains(&rec) {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&rec) {
                if let Ok(mut val) = serde_json::from_str::<Value>(&raw) {
                    let channel = entry.file_name().to_string_lossy().into_owned();
                    if let Some(obj) = val.as_object_mut() {
                        obj.entry("channel").or_insert_with(|| json!(channel));
                    }
                    found.push((channel, rec, val));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn print_output(as_json: bool, payload: &Value, human: &str) {
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(payload).unwrap_or_else(|_| "{}".into())
        );
    } else {
        println!("{human}");
    }
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let idx = args.iter().position(|a| a == flag)?;
    args.get(idx + 1).cloned()
}

pub fn run_link_phone(args: &[String]) -> i32 {
    let as_json = has_flag(args, "--json");
    let fail = |msg: &str| -> i32 {
        if as_json {
            let payload = json!({ "ok": false, "error": msg });
            println!(
                "{}",
                serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into())
            );
        } else {
            eprintln!("misty link-phone: {msg}");
        }
        1
    };

    let root = match misty_dir() {
        Ok(dir) => dir,
        Err(err) => return fail(&err),
    };
    let wanted_channel = flag_value(args, "--channel");
    let default_channel = misty_core::protocol::paths::channel(!cfg!(debug_assertions), "default");
    let records = scan_host_account_records(&root);
    let signed_in: Vec<(String, PathBuf, Value)> = records
        .into_iter()
        .filter(|(_, _, val)| val["signed_in"] == json!(true))
        .collect();

    let chosen = if let Some(ref ch) = wanted_channel {
        signed_in.into_iter().find(|(c, _, _)| c == ch)
    } else {
        signed_in
            .iter()
            .find(|(c, _, _)| c == &default_channel)
            .cloned()
            .or_else(|| signed_in.into_iter().next())
    };
    let Some((channel, _, record)) = chosen else {
        return fail(
            "This computer is not signed in yet. Sign in first with `misty host sign-in --server <address>` before linking your phone.",
        );
    };

    let session = record["session"].as_str().unwrap_or("").trim();
    let device_id = record["device_id"].as_str().unwrap_or("").trim();
    let server = record["server"].as_str().unwrap_or("").trim();
    let device_name = record["device_name"].as_str().unwrap_or("This computer");
    if session.is_empty() {
        return fail(
            "Host sign-in record is missing its session identifier. Re-run `misty host sign-in`.",
        );
    }

    let paths = match misty_core::protocol::SessionPaths::new(&root, &channel, session) {
        Ok(paths) => paths,
        Err(err) => return fail(&format!("Could not resolve host session paths: {err}")),
    };
    let vault = match crate::host::remote::realtime::open_vault(&paths) {
        Ok(vault) => vault,
        Err(err) => return fail(&format!("Could not open host credential vault: {err}")),
    };
    let owner = match crate::host::sign_in::owner_session::OwnerSession::load(&vault, session) {
        Ok(Some(owner)) => owner,
        Ok(None) => {
            return fail(
                "No signed-in terminal host session was found in this computer's vault. Run `misty host sign-in --server <address>` first.",
            );
        }
        Err(err) => return fail(&format!("Could not load host sign-in session: {err}")),
    };

    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => return fail(&format!("Could not start async runtime: {err}")),
    };
    let offer = match runtime.block_on(owner.post_with_device(
        "/auth/device/pair",
        (!device_id.is_empty()).then_some(device_id),
        &json!({}),
    )) {
        Ok(offer) => offer,
        Err(err) => {
            return fail(&format!(
                "Could not request a phone pairing code from the server: {err}"
            ));
        }
    };

    let id = offer["id"].as_str().unwrap_or("");
    let code = offer["code"].as_str().unwrap_or("");
    let pairing_url = offer["pairing_url"].as_str().unwrap_or("");
    let expires_in = offer["expires_in"].as_i64().unwrap_or(0);
    let expires_at = offer["expires_at"].as_str().unwrap_or("");
    if code.is_empty() {
        return fail("The server returned a pairing response without a code.");
    }

    let ticket = json!({
        "ok": true,
        "id": id,
        "code": code,
        "pairing_url": pairing_url,
        "expires_in": expires_in,
        "expires_at": expires_at,
        "server": server,
        "host": device_name,
        "device_id": device_id,
        "channel": channel,
    });
    let mut human = format!("Link your phone to Misty\n\n  Code: {code}\n");
    if !pairing_url.is_empty() {
        human.push_str(&format!("  Link: {pairing_url}\n"));
    }
    if !expires_at.is_empty() {
        human.push_str(&format!("  Expires: {expires_at}\n"));
    }
    human.push_str(
        "\nOpen Misty on your phone → Settings → Security → Link device and scan or enter this code.",
    );
    print_output(as_json, &ticket, &human);
    0
}

pub fn run_host_doctor(args: &[String]) -> i32 {
    let as_json = has_flag(args, "--json");
    let root = misty_dir().unwrap_or_else(|_| PathBuf::from(".misty"));
    let mut checks = Vec::new();
    let mut add = |name: &str, ok: bool, detail: String| {
        checks.push(json!({ "check": name, "ok": ok, "detail": detail }));
    };

    add(
        "data_root",
        root.exists(),
        format!(
            "{} ({})",
            root.display(),
            if root.exists() {
                "present"
            } else {
                "not created yet"
            }
        ),
    );
    let env_toml = root.join("environment.toml");
    add(
        "environment_toml",
        env_toml.exists(),
        if env_toml.exists() {
            format!("found at {}", env_toml.display())
        } else {
            "not configured yet (optional)".into()
        },
    );
    for bin in ["git", "claude", "codex", "gemini"] {
        let found =
            crate::host::runs::provider_probe::find_in_path(bin).map(|p| p.display().to_string());
        add(
            &format!("cli.{bin}"),
            found.is_some(),
            found.unwrap_or_else(|| "not found on PATH".into()),
        );
    }
    #[cfg(target_os = "linux")]
    {
        let user = std::env::var("USER").unwrap_or_default();
        let linger = Command::new("loginctl")
            .args(["show-user", &user, "-p", "Linger", "--value"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_else(|| "unknown".into());
        add(
            "systemd.linger",
            linger == "yes",
            format!("Linger={linger}"),
        );
    }
    let log_file = find_host_log_file(&root);
    add(
        "host_log_file",
        log_file.is_some(),
        log_file
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "no host log written yet".into()),
    );

    let payload = json!({
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "version": env!("CARGO_PKG_VERSION"),
        "data_root": root.display().to_string(),
        "checks": checks,
    });
    let mut human = format!(
        "Misty Host Doctor (v{}, {}/{})\nData folder: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        root.display()
    );
    for item in payload["checks"].as_array().into_iter().flatten() {
        let mark = if item["ok"] == json!(true) {
            "PASS"
        } else {
            "WARN"
        };
        human.push_str(&format!(
            "  [{mark}] {}: {}\n",
            item["check"].as_str().unwrap_or(""),
            item["detail"].as_str().unwrap_or("")
        ));
    }
    print_output(as_json, &payload, human.trim_end());
    0
}

fn find_host_log_file(root: &Path) -> Option<PathBuf> {
    let log_name = misty_core::protocol::paths::LOG_FILE;
    let mut candidates: Vec<PathBuf> = Vec::new();

    // Real host session logs live under `<root>/shared/host/<channel>/<session>/host.log`.
    let shared_host = root
        .join("shared")
        .join(misty_core::protocol::paths::HOST_FOLDER);
    if let Ok(channels) = fs::read_dir(&shared_host) {
        for channel in channels.flatten() {
            if !channel.path().is_dir() {
                continue;
            }
            if let Ok(sessions) = fs::read_dir(channel.path()) {
                for session in sessions.flatten() {
                    let log = session.path().join(log_name);
                    if log.is_file() {
                        candidates.push(log);
                    }
                }
            }
        }
    }

    let direct = root.join(log_name);
    if direct.is_file() {
        candidates.push(direct);
    }
    let logs = root.join("logs").join(log_name);
    if logs.is_file() {
        candidates.push(logs);
    }

    candidates.into_iter().max_by_key(|path| {
        fs::metadata(path)
            .and_then(|meta| meta.modified())
            .unwrap_or(UNIX_EPOCH)
    })
}

pub fn run_host_logs(args: &[String]) -> i32 {
    let as_json = has_flag(args, "--json");
    let lines_count: usize = flag_value(args, "--lines")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let root = misty_dir().unwrap_or_else(|_| PathBuf::from(".misty"));
    let Some(path) = find_host_log_file(&root) else {
        let payload = json!({ "path": null, "lines": [] });
        print_output(
            as_json,
            &payload,
            &format!("No host log file found under {}.", root.display()),
        );
        return 0;
    };
    let raw = fs::read_to_string(&path).unwrap_or_default();
    let all: Vec<&str> = raw.lines().collect();
    let start = all.len().saturating_sub(lines_count);
    let tail: Vec<String> = all[start..].iter().map(|s| (*s).to_owned()).collect();
    let payload = json!({
        "path": path.display().to_string(),
        "total_lines": all.len(),
        "lines": tail,
    });
    print_output(as_json, &payload, &tail.join("\n"));
    0
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<u64, String> {
    fs::create_dir_all(dst).map_err(|e| format!("create {}: {e}", dst.display()))?;
    let mut copied = 0u64;
    let entries = fs::read_dir(src).map_err(|e| format!("read {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let from = entry.path();
        let name = entry.file_name();
        if name == "data_root.json" || name == ".misty-migration-backup.json" {
            continue;
        }
        let to = dst.join(&name);
        if from.is_dir() {
            copied += copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            fs::copy(&from, &to).map_err(|e| format!("copy {}: {e}", from.display()))?;
            copied += 1;
        }
    }
    Ok(copied)
}

pub fn run_data_cmd(args: &[String]) -> i32 {
    let as_json = has_flag(args, "--json");
    let sub = args.first().map(String::as_str).unwrap_or("status");
    let target = args
        .get(1)
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from);
    let pointer = match pointer_file() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("misty data: {e}");
            return 1;
        }
    };

    match sub {
        "init" => {
            let Some(raw_dest) = target else {
                eprintln!("usage: misty data init <folder> [--json]");
                return 2;
            };
            let dest = match resolve_abs_path(&raw_dest) {
                Ok(p) => p,
                Err(err) => {
                    eprintln!("misty data init: {err}");
                    return 1;
                }
            };
            for sub_dir in ["sessions", "memory", "logs", "backups"] {
                if let Err(err) = fs::create_dir_all(dest.join(sub_dir)) {
                    eprintln!("misty data init: {err}");
                    return 1;
                }
            }
            let dest = fs::canonicalize(&dest).unwrap_or(dest);
            let meta = json!({
                "active_path": dest.display().to_string(),
                "initialized_at_ms": now_ms(),
            });
            if let Some(parent) = pointer.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Err(err) = fs::write(
                &pointer,
                serde_json::to_string_pretty(&meta).unwrap_or_default(),
            ) {
                eprintln!("misty data init: {err}");
                return 1;
            }
            print_output(
                as_json,
                &meta,
                &format!("Initialized Misty data folder at {}.", dest.display()),
            );
            0
        }
        "migrate" => {
            let Some(raw_dest) = target else {
                eprintln!("usage: misty data migrate <destination-folder> [--json]");
                return 2;
            };
            let current = match misty_dir() {
                Ok(p) => fs::canonicalize(&p).unwrap_or(p),
                Err(e) => {
                    eprintln!("misty data migrate: {e}");
                    return 1;
                }
            };
            let dest = match resolve_abs_path(&raw_dest) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("misty data migrate: {e}");
                    return 1;
                }
            };
            if current == dest || dest.starts_with(&current) || current.starts_with(&dest) {
                eprintln!(
                    "misty data migrate: destination cannot be the same as, inside, or an ancestor of the active data folder ({}).",
                    current.display()
                );
                return 1;
            }
            let mut migrated_entries: Vec<String> = Vec::new();
            if let Ok(entries) = fs::read_dir(&current) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name == "data_root.json" || name == ".misty-migration-backup.json" {
                        continue;
                    }
                    migrated_entries.push(name);
                }
            }
            migrated_entries.sort();
            let copied = match copy_dir_recursive(&current, &dest) {
                Ok(n) => n,
                Err(e) => {
                    eprintln!("misty data migrate: {e}");
                    return 1;
                }
            };
            let dest = fs::canonicalize(&dest).unwrap_or(dest);
            let meta = json!({
                "active_path": dest.display().to_string(),
                "previous_path": current.display().to_string(),
                "migrated_entries": migrated_entries,
                "migrated_files": copied,
                "migrated_at_ms": now_ms(),
            });
            let _ = fs::write(
                current.join(".misty-migration-backup.json"),
                serde_json::to_string_pretty(&meta).unwrap_or_default(),
            );
            if let Some(parent) = pointer.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Err(err) = fs::write(
                &pointer,
                serde_json::to_string_pretty(&meta).unwrap_or_default(),
            ) {
                eprintln!("misty data migrate: {err}");
                return 1;
            }
            print_output(
                as_json,
                &meta,
                &format!(
                    "Migrated {copied} files from {} to {}. Run `misty data cleanup` after verifying.",
                    current.display(),
                    dest.display()
                ),
            );
            0
        }
        "recover" => {
            let current_ptr: Value = fs::read_to_string(&pointer)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({}));
            let restore_path = target
                .map(|p| resolve_abs_path(&p).map(|r| r.display().to_string()))
                .transpose()
                .unwrap_or(None)
                .or_else(|| current_ptr["previous_path"].as_str().map(str::to_owned));
            let Some(restore_path) = restore_path else {
                eprintln!("misty data recover: no previous data folder recorded; pass a folder path explicitly.");
                return 1;
            };
            let meta = json!({
                "active_path": restore_path,
                "recovered_at_ms": now_ms(),
            });
            if let Some(parent) = pointer.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(
                &pointer,
                serde_json::to_string_pretty(&meta).unwrap_or_default(),
            );
            print_output(
                as_json,
                &meta,
                &format!("Recovered Misty data folder pointer to {restore_path}."),
            );
            0
        }
        "cleanup" => {
            let current_ptr: Value = fs::read_to_string(&pointer)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({}));
            let Some(prev) = current_ptr["previous_path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
            else {
                let payload =
                    json!({ "cleaned": false, "reason": "no previous migration backup recorded" });
                print_output(
                    as_json,
                    &payload,
                    "No previous migration backup to clean up.",
                );
                return 0;
            };
            let Some(active) = current_ptr["active_path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
            else {
                eprintln!("misty data cleanup: active_path is missing from data_root.json; refusing to delete backup.");
                return 1;
            };
            let Ok(active_canon) = fs::canonicalize(active) else {
                eprintln!("misty data cleanup: active data folder `{active}` does not exist; refusing to delete backup.");
                return 1;
            };
            let Ok(prev_canon) = fs::canonicalize(prev) else {
                let updated = json!({
                    "active_path": active_canon.display().to_string(),
                    "cleaned_previous": prev,
                    "removed_entries": 0,
                    "cleaned_at_ms": now_ms(),
                });
                let _ = fs::write(
                    &pointer,
                    serde_json::to_string_pretty(&updated).unwrap_or_default(),
                );
                print_output(
                    as_json,
                    &updated,
                    &format!("Previous folder {prev} was already gone."),
                );
                return 0;
            };
            if active_canon == prev_canon
                || active_canon.starts_with(&prev_canon)
                || prev_canon.starts_with(&active_canon)
            {
                eprintln!("misty data cleanup: refusing to delete overlapping active/previous data folders.");
                return 1;
            }
            let marker = prev_canon.join(".misty-migration-backup.json");
            let marker_json: Option<Value> = fs::read_to_string(&marker)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok());
            if let Some(ref m) = marker_json {
                let recorded_active = m["active_path"]
                    .as_str()
                    .and_then(|p| fs::canonicalize(p).ok());
                if recorded_active.as_deref() != Some(active_canon.as_path()) {
                    eprintln!("misty data cleanup: backup marker does not match active data folder; refusing to delete backup.");
                    return 1;
                }
            } else {
                eprintln!("misty data cleanup: migration backup marker missing in {prev}; refusing to delete unverified directory.");
                return 1;
            }

            let listed_entries: Vec<String> = marker_json
                .as_ref()
                .and_then(|m| m["migrated_entries"].as_array())
                .or_else(|| current_ptr["migrated_entries"].as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_else(|| {
                    fs::read_dir(&prev_canon)
                        .ok()
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                });

            let mut removed_entries = 0u64;
            for name in listed_entries {
                if name.is_empty()
                    || name == "."
                    || name == ".."
                    || name == "data_root.json"
                    || name == ".misty-migration-backup.json"
                    || name.contains('/')
                    || name.contains('\\')
                {
                    continue;
                }
                let entry_path = prev_canon.join(&name);
                let Ok(meta) = fs::symlink_metadata(&entry_path) else {
                    continue;
                };
                let res = if meta.is_dir() {
                    fs::remove_dir_all(&entry_path)
                } else {
                    fs::remove_file(&entry_path)
                };
                if res.is_ok() {
                    removed_entries += 1;
                }
            }
            let _ = fs::remove_file(&marker);

            let updated = json!({
                "cleaned": true,
                "active_path": active_canon.display().to_string(),
                "cleaned_previous": prev_canon.display().to_string(),
                "removed_entries": removed_entries,
                "cleaned_at_ms": now_ms(),
            });
            let _ = fs::write(
                &pointer,
                serde_json::to_string_pretty(&updated).unwrap_or_default(),
            );
            print_output(
                as_json,
                &updated,
                &format!(
                    "Cleaned {removed_entries} migrated backup entries from {}.",
                    prev_canon.display()
                ),
            );
            0
        }
        _ => {
            let active = misty_dir().unwrap_or_else(|_| PathBuf::from(".misty"));
            let payload = json!({ "active_path": active.display().to_string() });
            print_output(
                as_json,
                &payload,
                &format!(
                    "Active Misty data folder: {}\nCommands: misty data init|migrate|recover|cleanup <folder>",
                    active.display()
                ),
            );
            0
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CliComment {
    id: String,
    file: String,
    body: String,
    resolved: bool,
    created_at_ms: u64,
}

pub fn run_worktree_cmd(args: &[String]) -> i32 {
    let as_json = has_flag(args, "--json");
    let positionals = positional_args(args, &["--repo", "--branch", "--path"]);
    let sub = positionals.first().map(String::as_str).unwrap_or("list");
    let repo = flag_value(args, "--repo")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    match sub {
        "list" => {
            let out = Command::new("git")
                .args(["worktree", "list", "--porcelain"])
                .env("GIT_TERMINAL_PROMPT", "0")
                .current_dir(&repo)
                .output();
            let Ok(out) = out else {
                eprintln!("misty worktree list: could not run git");
                return 1;
            };
            if !out.status.success() {
                eprintln!(
                    "misty worktree list: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                );
                return 1;
            }
            let text = String::from_utf8_lossy(&out.stdout);
            let mut entries = Vec::new();
            let mut cur_path = String::new();
            let mut cur_branch = String::new();
            for line in text.lines().chain(std::iter::once("")) {
                if let Some(p) = line.strip_prefix("worktree ") {
                    cur_path = p.trim().to_owned();
                } else if let Some(b) = line.strip_prefix("branch refs/heads/") {
                    cur_branch = b.trim().to_owned();
                } else if line.trim().is_empty() && !cur_path.is_empty() {
                    entries.push(json!({ "path": cur_path, "branch": cur_branch }));
                    cur_path = String::new();
                    cur_branch = String::new();
                }
            }
            let payload = json!({ "repo": repo.display().to_string(), "worktrees": entries });
            let human = entries
                .iter()
                .map(|e| {
                    format!(
                        "{}  [{}]",
                        e["path"].as_str().unwrap_or(""),
                        e["branch"].as_str().unwrap_or("detached")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            print_output(as_json, &payload, &human);
            0
        }
        "create" => {
            let Some(raw_branch) =
                flag_value(args, "--branch").or_else(|| positionals.get(1).cloned())
            else {
                eprintln!("usage: misty worktree create --branch <name> [--repo <path>] [--json]");
                return 2;
            };
            let branch =
                match misty_core::project::path::check_git_ref_arg(&raw_branch, "branch name") {
                    Ok(b) => b,
                    Err(err) => {
                        eprintln!("misty worktree create: {err}");
                        return 2;
                    }
                };
            let branch_path = Path::new(&branch);
            if branch.starts_with('/')
                || branch.ends_with('/')
                || branch_path.is_absolute()
                || branch_path
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
            {
                eprintln!("misty worktree create: invalid branch path `{branch}`.");
                return 2;
            }
            let repo_canon = fs::canonicalize(&repo).unwrap_or_else(|_| repo.clone());
            let worktrees_root = repo_canon.join(".worktrees");
            let dest = worktrees_root.join(&branch);
            if !dest.starts_with(&worktrees_root) {
                eprintln!("misty worktree create: worktree path escapes repository.");
                return 2;
            }
            let out = Command::new("git")
                .args(["worktree", "add", "-b", &branch, "--"])
                .arg(&dest)
                .env("GIT_TERMINAL_PROMPT", "0")
                .current_dir(&repo_canon)
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    let payload = json!({ "created": true, "branch": branch, "path": dest.display().to_string() });
                    print_output(
                        as_json,
                        &payload,
                        &format!("Created worktree {} on branch {}.", dest.display(), branch),
                    );
                    0
                }
                Ok(o) => {
                    eprintln!(
                        "misty worktree create: {}",
                        String::from_utf8_lossy(&o.stderr).trim()
                    );
                    1
                }
                Err(e) => {
                    eprintln!("misty worktree create: {e}");
                    1
                }
            }
        }
        "remove" => {
            let Some(raw_target) =
                flag_value(args, "--path").or_else(|| positionals.get(1).cloned())
            else {
                eprintln!(
                    "usage: misty worktree remove --path <worktree-path> [--repo <path>] [--json]"
                );
                return 2;
            };
            let trimmed = raw_target.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('-')
                || Path::new(trimmed)
                    .components()
                    .any(|c| matches!(c, Component::ParentDir))
            {
                eprintln!("misty worktree remove: invalid worktree path `{raw_target}`.");
                return 2;
            }
            let repo_canon = match fs::canonicalize(&repo) {
                Ok(p) => p,
                Err(err) => {
                    eprintln!("misty worktree remove: invalid repo path: {err}");
                    return 1;
                }
            };
            let candidate = if Path::new(trimmed).is_absolute() {
                PathBuf::from(trimmed)
            } else {
                repo_canon.join(trimmed)
            };
            let resolved = match fs::canonicalize(&candidate) {
                Ok(p) => p,
                Err(err) => {
                    eprintln!("misty worktree remove: could not resolve worktree path: {err}");
                    return 1;
                }
            };
            if resolved == repo_canon || !resolved.starts_with(&repo_canon) {
                eprintln!(
                    "misty worktree remove: refusing to remove path outside repository ({}).",
                    repo_canon.display()
                );
                return 2;
            }
            let out = Command::new("git")
                .args(["worktree", "remove", "--"])
                .arg(&resolved)
                .env("GIT_TERMINAL_PROMPT", "0")
                .current_dir(&repo_canon)
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    let payload =
                        json!({ "removed": true, "path": resolved.display().to_string() });
                    print_output(
                        as_json,
                        &payload,
                        &format!("Removed worktree {}.", resolved.display()),
                    );
                    0
                }
                Ok(o) => {
                    eprintln!(
                        "misty worktree remove: {}",
                        String::from_utf8_lossy(&o.stderr).trim()
                    );
                    1
                }
                Err(e) => {
                    eprintln!("misty worktree remove: {e}");
                    1
                }
            }
        }
        _ => {
            eprintln!("usage: misty worktree list|create|remove [--repo <path>] [--branch <name>] [--json]");
            2
        }
    }
}

pub fn run_comments_cmd(args: &[String]) -> i32 {
    let as_json = has_flag(args, "--json");
    let sub = args.first().map(String::as_str).unwrap_or("list");
    let repo = flag_value(args, "--repo")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let store_path = repo.join(".misty").join("comments.json");
    let mut items: Vec<CliComment> = fs::read_to_string(&store_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    match sub {
        "list" => {
            let payload = json!({ "comments": items });
            let human = if items.is_empty() {
                "No comments recorded in this repository.".into()
            } else {
                items
                    .iter()
                    .map(|c| {
                        format!(
                            "[{}] {} ({}) — {}",
                            if c.resolved { "resolved" } else { "open" },
                            c.id,
                            c.file,
                            c.body
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            print_output(as_json, &payload, &human);
            0
        }
        "add" => {
            let file = flag_value(args, "--file").unwrap_or_else(|| "README.md".into());
            let Some(body) = flag_value(args, "--body") else {
                eprintln!("usage: misty comments add --file <path> --body <text> [--repo <path>] [--json]");
                return 2;
            };
            let item = CliComment {
                id: format!("cmt_{}", now_ms()),
                file,
                body,
                resolved: false,
                created_at_ms: now_ms(),
            };
            items.push(item.clone());
            if let Some(parent) = store_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(
                &store_path,
                serde_json::to_string_pretty(&items).unwrap_or_default(),
            );
            let payload = json!({ "comment": item });
            print_output(as_json, &payload, &format!("Added comment {}.", item.id));
            0
        }
        "resolve" => {
            let Some(id) = flag_value(args, "--id").or_else(|| args.get(1).cloned()) else {
                eprintln!(
                    "usage: misty comments resolve --id <comment-id> [--repo <path>] [--json]"
                );
                return 2;
            };
            let mut found = false;
            for item in &mut items {
                if item.id == id {
                    item.resolved = true;
                    found = true;
                }
            }
            if !found {
                eprintln!("misty comments resolve: comment {id} not found");
                return 1;
            }
            let _ = fs::write(
                &store_path,
                serde_json::to_string_pretty(&items).unwrap_or_default(),
            );
            let payload = json!({ "resolved": true, "id": id });
            print_output(as_json, &payload, &format!("Resolved comment {id}."));
            0
        }
        _ => {
            eprintln!("usage: misty comments list|add|resolve [--file <path>] [--body <text>] [--id <id>] [--json]");
            2
        }
    }
}

pub fn run_accounts_cmd(args: &[String]) -> i32 {
    let as_json = has_flag(args, "--json");
    let positionals = positional_args(args, &["--channel"]);
    let sub = positionals.first().map(String::as_str).unwrap_or("list");
    let root = misty_dir().unwrap_or_else(|_| PathBuf::from(".misty"));
    let records: Vec<Value> = scan_host_account_records(&root)
        .into_iter()
        .map(|(_, _, val)| val)
        .collect();
    if sub == "current" {
        let default_ch = misty_core::protocol::paths::channel(!cfg!(debug_assertions), "default");
        let current = records
            .iter()
            .find(|r| r["signed_in"] == json!(true) && r["channel"].as_str() == Some(&default_ch))
            .or_else(|| records.iter().find(|r| r["signed_in"] == json!(true)))
            .cloned();
        let payload = json!({
            "data_root": root.display().to_string(),
            "current": current,
        });
        let human = match &current {
            Some(r) => format!(
                "{} ({}) on {} [{}]",
                r["person"].as_str().unwrap_or("unknown"),
                r["device_name"].as_str().unwrap_or("host"),
                r["server"].as_str().unwrap_or("misty"),
                r["channel"].as_str().unwrap_or("default")
            ),
            None => "No signed-in host account found on this computer.".into(),
        };
        print_output(as_json, &payload, &human);
        return 0;
    }
    let payload = json!({ "data_root": root.display().to_string(), "accounts": records });
    let human = if records.is_empty() {
        "No signed-in host accounts found on this computer.".into()
    } else {
        records
            .iter()
            .map(|r| {
                let status = if r["signed_in"] == json!(true) {
                    "signed in"
                } else {
                    "signed out"
                };
                format!(
                    "{} ({}) on {} [{} · {}]",
                    r["person"].as_str().unwrap_or("unknown"),
                    r["device_name"].as_str().unwrap_or("host"),
                    r["server"].as_str().unwrap_or("misty"),
                    r["channel"].as_str().unwrap_or("default"),
                    status
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    print_output(as_json, &payload, &human);
    0
}

pub fn run_profiles_cmd(args: &[String]) -> i32 {
    let as_json = has_flag(args, "--json");
    let root = misty_dir().unwrap_or_else(|_| PathBuf::from(".misty"));
    let mut profiles = Vec::new();
    let mut seen = BTreeSet::new();

    // 1. `~/.misty/profiles/*`
    let profiles_dir = root.join("profiles");
    if let Ok(entries) = fs::read_dir(&profiles_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if seen.insert(path.clone()) {
                profiles.push(json!({
                    "name": name,
                    "kind": "profile",
                    "path": path.display().to_string(),
                }));
            }
        }
    }

    // 2. Desktop channel profile directories (`<root>/rel/*`, `<root>/dev/*`).
    for channel in ["rel", "dev"] {
        let dir = root.join(channel);
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                if seen.insert(path.clone()) {
                    profiles.push(json!({
                        "name": name,
                        "channel": channel,
                        "kind": "desktop_profile",
                        "path": path.display().to_string(),
                    }));
                }
            }
        }
    }

    // 3. Host channel records (`<root>/shared/host/*/computer.json`).
    for (channel, path, val) in scan_host_account_records(&root) {
        if seen.insert(path.clone()) {
            profiles.push(json!({
                "name": val["person"].as_str().unwrap_or(&channel),
                "channel": channel,
                "kind": "host_account",
                "signed_in": val["signed_in"],
                "server": val["server"],
                "path": path.display().to_string(),
            }));
        }
    }

    let payload = json!({
        "data_root": root.display().to_string(),
        "profiles": profiles,
    });
    let human = if profiles.is_empty() {
        "No Misty profiles found on this computer.".into()
    } else {
        profiles
            .iter()
            .map(|p| {
                let kind = p["kind"].as_str().unwrap_or("profile");
                let name = p["name"].as_str().unwrap_or("unknown");
                let path = p["path"].as_str().unwrap_or("");
                format!("{name} [{kind}] — {path}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    print_output(as_json, &payload, &human);
    0
}

/// Handles top-level user CLI commands (`link-phone`, `worktree`, `comments`, `accounts`, `profiles`, `data`, `host ...`).
/// Returns `Some(exit_code)` when handled, or `None` to fall through to the in-run agent API.
pub fn try_user_cli(args: &[String]) -> Option<i32> {
    let first = args.first()?.as_str();
    match first {
        "link-phone" => Some(run_link_phone(&args[1..])),
        "worktree" => Some(run_worktree_cmd(&args[1..])),
        "comments" => Some(run_comments_cmd(&args[1..])),
        "accounts" => Some(run_accounts_cmd(&args[1..])),
        "profiles" => Some(run_profiles_cmd(&args[1..])),
        "data" => Some(run_data_cmd(&args[1..])),
        verb if chats::VERBS.contains(&verb) => Some(chats::hand_on(args)),
        "host" => match args.get(1).map(String::as_str) {
            Some("doctor") => Some(run_host_doctor(&args[2..])),
            Some("logs") => Some(run_host_logs(&args[2..])),
            Some("link-phone") => Some(run_link_phone(&args[2..])),
            Some("data") => Some(run_data_cmd(&args[2..])),
            _ => {
                let os_args: Vec<OsString> = args[1..].iter().map(OsString::from).collect();
                Some(crate::host::run(&os_args))
            }
        },
        _ => None,
    }
}
