//! The domains the app serves itself, with no window: worktrees, local devices and the code host. The
//! run's gate has let a call through before it gets here (`run_control/local_tools.rs`), as with
//! every other tool. A folder a call names is one the run works in, or one the person lets the
//! agent use; they are asked about any other.
use std::path::{Path, PathBuf};

use misty_core::files::Access;
use serde_json::{json, Value};

use crate::agents::run_control::tool_policy::{action_of, RunFacts};
use crate::files::{
    agent_ask::ready_in_run,
    agent_authorize::{shown, AgentCaller, Kept},
};
use crate::project::misty_json;

/// Set only by the gate, once the person said yes to losing the unsaved work in this folder.
pub(crate) const UNSAVED_IN: &str = "mistyUnsavedWorkIn";

const WORKTREE: &str = "app.misty.worktree";

/// The domain of a tool that is served here.
pub(crate) fn served(tool: &str) -> Option<&str> {
    tool.strip_prefix("app.misty.")
        .filter(|domain| matches!(*domain, "worktree" | "device" | "forge" | "ports"))
}

fn run_cli_in(folder: &Path, program: &str, args: &[String]) -> Result<String, String> {
    let output = std::process::Command::new(program)
        .args(args)
        .current_dir(folder)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|err| format!("Couldn't run `{program}`: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("`{program}` exited with {}", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A repository can name programs for Git to run: one that watches its files, and its hooks. An agent
/// may have written them there, so neither runs.
fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    let still = [
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
    ];
    let args: Vec<String> = still
        .iter()
        .chain(args)
        .map(|arg| (*arg).to_owned())
        .collect();
    run_cli_in(folder, "git", &args)
}

fn word<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// What the person is told before a worktree goes.
#[derive(Debug, PartialEq)]
pub(crate) struct Removal {
    pub(crate) question: String,
    /// The folder, when it holds work that would be lost.
    pub(crate) unsaved: Option<PathBuf>,
}

fn removal(folder: &Path) -> Removal {
    let name = shown(folder);
    match misty_json::has_unsaved_work(folder) {
        Ok(false) => Removal {
            question: format!(
                "This removes the folder \u{201c}{name}\u{201d}. It has no unsaved work, but files Git ignores there go too."
            ),
            unsaved: None,
        },
        Ok(true) => Removal {
            question: format!(
                "\u{201c}{name}\u{201d} has unsaved work. Removing the folder deletes that work for good."
            ),
            unsaved: Some(folder.to_path_buf()),
        },
        Err(_) => Removal {
            question: format!(
                "\u{201c}{name}\u{201d} may have unsaved work. Removing the folder deletes it for good."
            ),
            unsaved: Some(folder.to_path_buf()),
        },
    }
}

/// What to ask before this call, when it removes a worktree.
pub(crate) async fn removal_of(run_id: &str, tool: &str, input: &Value) -> Option<Removal> {
    if tool != WORKTREE || action_of(input) != "remove" {
        return None;
    }
    let path = super::runs::folder_of(run_id)?.join(word(input, "path")?);
    tokio::task::spawn_blocking(move || {
        removal(&crate::files::agent_authorize::resolve(&path).unwrap_or(path))
    })
    .await
    .ok()
}

/// Where a worktree goes when the call doesn't say.
fn usual_place(folder: &Path, branch: &str) -> Result<PathBuf, String> {
    let config = misty_json::read_config(&folder.to_string_lossy())?;
    let base = config
        .and_then(|config| config.worktree.directory)
        .map_or_else(|| folder.join(".worktrees"), |dir| folder.join(dir));
    Ok(base.join(branch.replace('/', "-")))
}

fn branch_name(folder: &Path, args: &Value) -> Result<String, String> {
    let branch = word(args, "branch").ok_or("worktree.create requires `branch`.")?;
    let config = misty_json::read_config(&folder.to_string_lossy())?;
    let prefixed = match config
        .as_ref()
        .and_then(|config| config.worktree.branch_prefix.as_deref())
    {
        Some(prefix) if !branch.starts_with(prefix) => format!("{prefix}{branch}"),
        _ => branch.to_owned(),
    };
    if prefixed.starts_with('-') || word(args, "base").is_some_and(|base| base.starts_with('-')) {
        return Err("A branch name can't start with a dash.".into());
    }
    Ok(prefixed)
}

/// The path an action is about and what it does there, before the person's answers are looked at.
fn wanted(
    folder: &Path,
    domain: &str,
    action: &str,
    args: &Value,
) -> Result<Option<(PathBuf, Access)>, String> {
    let named = word(args, "path");
    Ok(match (domain, action) {
        ("worktree", "status") => named.map(|path| (folder.join(path), Access::Read)),
        ("worktree", "create") => {
            let branch = branch_name(folder, args)?;
            let path = match named {
                Some(path) => folder.join(path),
                None => usual_place(folder, &branch)?,
            };
            Some((path, Access::Write))
        }
        ("worktree", "settle" | "remove") => {
            let path = named.ok_or_else(|| format!("worktree.{action} requires `path`."))?;
            Some((folder.join(path), Access::Write))
        }
        ("device", "screenshot") => Some((
            save_path(folder, named.unwrap_or("outputs/simulator.png"))?,
            Access::Write,
        )),
        _ => None,
    })
}

fn save_path(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let relative = Path::new(name.trim());
    let inside = !name.trim().is_empty()
        && relative
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
    if !inside {
        return Err(format!(
            "Path must name a file inside your working folder, such as \"outputs/simulator.png\"; {name:?} doesn't. Nothing was run."
        ));
    }
    Ok(folder.join(relative))
}

/// Runs one call that the gate let through.
pub(crate) async fn call(
    app: &tauri::AppHandle,
    facts: &RunFacts,
    tool: &str,
    args: Value,
) -> Result<Value, String> {
    let domain = served(tool)
        .ok_or_else(|| format!("There is no tool named {tool}."))?
        .to_owned();
    let action = action_of(&args).to_owned();
    let folder = super::runs::folder_of(&facts.run_id)
        .ok_or_else(|| format!("{domain}.{action} requires a working folder for this run."))?;
    let target = match wanted(&folder, &domain, &action, &args)? {
        None => None,
        Some((path, access)) => {
            let caller = AgentCaller {
                kept: Kept::App(app.clone()),
                agent: facts.agent_id.clone(),
                chat: facts.conversation_id.clone(),
                run: facts.run_id.clone(),
                op: format!("{domain}.{action}"),
            };
            Some(ready_in_run(&caller, &folder, &path, access).await?)
        }
    };
    let is_bot = facts.is_bot;
    let app_handle = app.clone();
    let agent_label = super::runs::request_of(&facts.run_id)
        .and_then(|body| {
            body["agent_name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    body["engine"]["id"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|id| super::engine_name(id).to_owned())
                })
        })
        .or_else(|| {
            let id = facts.agent_id.trim();
            (!id.is_empty()).then(|| id.to_owned())
        })
        .unwrap_or_else(|| "Agent".to_owned());
    tokio::task::spawn_blocking(move || {
        run_with_app(
            Some(&app_handle),
            &agent_label,
            &folder,
            target,
            &domain,
            &action,
            &args,
            is_bot,
        )
    })
    .await
    .unwrap_or_else(|err| Err(err.to_string()))
}

fn is_protected_branch(folder: &Path, branch: &str) -> bool {
    let trimmed = branch.trim();
    if misty_agents::tools::is_protected_default_branch(trimmed) {
        return true;
    }
    if let Ok(head) = git(
        folder,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ) {
        let default_branch = head.trim().strip_prefix("origin/").unwrap_or(head.trim());
        if !default_branch.is_empty() && default_branch.eq_ignore_ascii_case(trimmed) {
            return true;
        }
    }
    false
}

fn remove(folder: &Path, target: &Path, args: &Value, is_bot: bool) -> Result<Value, String> {
    let path = target.to_string_lossy().into_owned();
    let mut words = vec!["worktree", "remove"];
    if is_bot
        && (args["force"].as_bool() == Some(true)
            || args[UNSAVED_IN].as_str() == Some(path.as_str()))
    {
        return Err("Bots cannot force-remove git worktrees.".into());
    }
    let force_confirmed = !is_bot && args[UNSAVED_IN].as_str() == Some(path.as_str());
    if force_confirmed {
        words.push("--force");
    } else if misty_json::has_unsaved_work(target).unwrap_or(true) {
        return Err(format!(
            "{} has unsaved work, so it was left as it is. Call worktree.remove again and the person is asked about that work.",
            shown(target)
        ));
    }
    let settle = if args["skipSettle"].as_bool() == Some(true) {
        None
    } else {
        let outcome = misty_json::run_worktree_settle_script(
            folder,
            target,
            misty_json::SETTLE_SCRIPT_TIMEOUT,
        )?;
        if outcome.needs_trust {
            return Err(outcome.error.unwrap_or_else(|| {
                "Repository cleanup script in misty.json is not trusted yet. Review and trust it before removing the worktree.".into()
            }));
        }
        if let Some(ref err) = outcome.error {
            if !force_confirmed {
                return Err(format!("Cleanup script failed before removal: {err}"));
            }
        }
        Some(outcome)
    };
    words.extend(["--", path.as_str()]);
    let out = git(folder, &words)?;
    Ok(json!({ "ok": true, "path": path, "output": out, "settle": settle }))
}

#[cfg(test)]
fn run(
    folder: &Path,
    target: Option<PathBuf>,
    domain: &str,
    action: &str,
    args: &Value,
    is_bot: bool,
) -> Result<Value, String> {
    run_with_app(None, "Agent", folder, target, domain, action, args, is_bot)
}

#[allow(clippy::too_many_arguments)]
fn run_with_app(
    app: Option<&tauri::AppHandle>,
    agent_label: &str,
    folder: &Path,
    target: Option<PathBuf>,
    domain: &str,
    action: &str,
    args: &Value,
    is_bot: bool,
) -> Result<Value, String> {
    let folder = folder.to_path_buf();
    let place = || target.clone().ok_or("Say `path`.");
    match (domain, action) {
        ("worktree", "list") => {
            let out = git(&folder, &["worktree", "list", "--porcelain"])?;
            Ok(json!({ "ok": true, "output": out }))
        }
        ("worktree", "status") => {
            let target = target.unwrap_or(folder);
            let out = git(&target, &["status", "--short", "--branch"])?;
            Ok(json!({ "ok": true, "path": target.display().to_string(), "status": out }))
        }
        ("worktree", "create") => {
            let (branch, target) = (branch_name(&folder, args)?, place()?);
            let path = target.to_string_lossy().into_owned();
            let mut words = vec!["worktree", "add", "-b", &branch, &path];
            words.extend(word(args, "base"));
            let out = git(&folder, &words)?;
            let hooks = misty_json::apply_worktree_create_hooks(&folder, &target)?;
            Ok(json!({ "ok": true, "branch": branch, "path": path, "output": out, "hooks": hooks }))
        }
        ("worktree", "settle") => {
            let target = place()?;
            let hooks = misty_json::apply_worktree_settle_hooks(&folder, &target)?;
            Ok(json!({ "ok": true, "path": target.display().to_string(), "hooks": hooks }))
        }
        ("worktree", "remove") => remove(&folder, &place()?, args, is_bot),
        ("device", "list") => {
            let ios = run_cli_in(
                &folder,
                "xcrun",
                &[
                    "simctl".into(),
                    "list".into(),
                    "devices".into(),
                    "available".into(),
                    "-j".into(),
                ],
            )
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok());
            let android = run_cli_in(&folder, "adb", &["devices".into(), "-l".into()]).ok();
            Ok(json!({ "ok": true, "ios": ios, "android": android }))
        }
        ("device", "boot") => {
            let raw_udid = args["udid"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("device.boot requires `udid`.")?;
            let udid = crate::devices::simulators_extra::valid_id(raw_udid)?;
            let out = run_cli_in(
                &folder,
                "xcrun",
                &["simctl".into(), "boot".into(), udid.to_owned()],
            )?;
            crate::devices::simulators_extra::note_agent_simulator_action(
                app,
                udid,
                agent_label,
                "boot",
            );
            Ok(json!({ "ok": true, "udid": udid, "output": out }))
        }
        ("device", "open_url") => {
            let raw_udid = args["udid"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("booted");
            let udid = crate::devices::simulators_extra::valid_id(raw_udid)?;
            let url = args["url"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("device.open_url requires `url`.")?;
            if url.starts_with('-') || url.len() > 4096 || url.chars().any(char::is_control) {
                return Err("Invalid URL for device.open_url.".into());
            }
            let out = run_cli_in(
                &folder,
                "xcrun",
                &[
                    "simctl".into(),
                    "openurl".into(),
                    udid.to_owned(),
                    url.to_owned(),
                ],
            )?;
            crate::devices::simulators_extra::note_agent_simulator_action(
                app,
                udid,
                agent_label,
                "open_url",
            );
            Ok(json!({ "ok": true, "udid": udid, "url": url, "output": out }))
        }
        ("device", "screenshot") => {
            let raw_udid = args["udid"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("booted");
            let udid = crate::devices::simulators_extra::valid_id(raw_udid)?;
            let target = target.ok_or("Say where to save the picture.")?;
            if let Some(parent) = target.parent() {
                let _ = misty_core::files::fs::create_dir_all(parent);
            }
            let out = run_cli_in(
                &folder,
                "xcrun",
                &[
                    "simctl".into(),
                    "io".into(),
                    udid.to_owned(),
                    "screenshot".into(),
                    target.to_string_lossy().into_owned(),
                ],
            )?;
            crate::devices::simulators_extra::note_agent_simulator_action(
                app,
                udid,
                agent_label,
                "screenshot",
            );
            Ok(json!({ "ok": true, "savedTo": target.display().to_string(), "output": out }))
        }
        ("device", "tap") => {
            let raw_udid = args["udid"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("booted");
            let udid = crate::devices::simulators_extra::valid_id(raw_udid)?;
            let x = args["x"].as_i64().ok_or("device.tap requires `x`.")?;
            let y = args["y"].as_i64().ok_or("device.tap requires `y`.")?;
            let platform = args["platform"].as_str().unwrap_or("");
            let out = if platform.starts_with("android") || udid.starts_with("emulator-") {
                run_cli_in(
                    &folder,
                    "adb",
                    &[
                        "-s".into(),
                        udid.into(),
                        "shell".into(),
                        "input".into(),
                        "tap".into(),
                        x.to_string(),
                        y.to_string(),
                    ],
                )?
            } else {
                run_cli_in(
                    &folder,
                    "idb",
                    &[
                        "ui".into(),
                        "tap".into(),
                        "--udid".into(),
                        udid.into(),
                        x.to_string(),
                        y.to_string(),
                    ],
                )?
            };
            crate::devices::simulators_extra::note_agent_simulator_action(
                app,
                udid,
                agent_label,
                "tap",
            );
            Ok(json!({ "ok": true, "udid": udid, "x": x, "y": y, "output": out }))
        }
        ("device", "swipe") => {
            let raw_udid = args["udid"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("booted");
            let udid = crate::devices::simulators_extra::valid_id(raw_udid)?;
            let x1 = args["x1"].as_i64().ok_or("device.swipe requires `x1`.")?;
            let y1 = args["y1"].as_i64().ok_or("device.swipe requires `y1`.")?;
            let x2 = args["x2"].as_i64().ok_or("device.swipe requires `x2`.")?;
            let y2 = args["y2"].as_i64().ok_or("device.swipe requires `y2`.")?;
            let dur = args["durationMs"].as_i64().unwrap_or(250).clamp(50, 5000);
            let platform = args["platform"].as_str().unwrap_or("");
            let out = if platform.starts_with("android") || udid.starts_with("emulator-") {
                run_cli_in(
                    &folder,
                    "adb",
                    &[
                        "-s".into(),
                        udid.into(),
                        "shell".into(),
                        "input".into(),
                        "swipe".into(),
                        x1.to_string(),
                        y1.to_string(),
                        x2.to_string(),
                        y2.to_string(),
                        dur.to_string(),
                    ],
                )?
            } else {
                run_cli_in(
                    &folder,
                    "idb",
                    &[
                        "ui".into(),
                        "swipe".into(),
                        "--udid".into(),
                        udid.into(),
                        x1.to_string(),
                        y1.to_string(),
                        x2.to_string(),
                        y2.to_string(),
                    ],
                )?
            };
            crate::devices::simulators_extra::note_agent_simulator_action(
                app,
                udid,
                agent_label,
                "swipe",
            );
            Ok(json!({ "ok": true, "udid": udid, "output": out }))
        }
        ("device", "type_text") => {
            let raw_udid = args["udid"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("booted");
            let udid = crate::devices::simulators_extra::valid_id(raw_udid)?;
            let text = args["text"].as_str().unwrap_or("");
            if text.is_empty() || text.len() > 2048 || text.contains(['\0', '\r', '\n']) {
                return Err(
                    "device.type_text requires single-line `text` (up to 2048 chars).".into(),
                );
            }
            let platform = args["platform"].as_str().unwrap_or("");
            let out = if platform.starts_with("android") || udid.starts_with("emulator-") {
                let quoted =
                    crate::devices::simulators_extra::posix_single_quote(&text.replace(' ', "%s"));
                run_cli_in(
                    &folder,
                    "adb",
                    &[
                        "-s".into(),
                        udid.into(),
                        "shell".into(),
                        "input".into(),
                        "text".into(),
                        quoted,
                    ],
                )?
            } else {
                run_cli_in(
                    &folder,
                    "idb",
                    &[
                        "ui".into(),
                        "text".into(),
                        "--udid".into(),
                        udid.into(),
                        text.into(),
                    ],
                )?
            };
            crate::devices::simulators_extra::note_agent_simulator_action(
                app,
                udid,
                agent_label,
                "type_text",
            );
            Ok(json!({ "ok": true, "udid": udid, "output": out }))
        }
        ("device", "rotate") => {
            let raw_udid = args["udid"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("booted");
            let udid = crate::devices::simulators_extra::valid_id(raw_udid)?;
            let orientation = args["orientation"]
                .as_str()
                .unwrap_or("portrait")
                .to_ascii_lowercase();
            if !matches!(orientation.as_str(), "portrait" | "landscape") {
                return Err(
                    "device.rotate `orientation` must be `portrait` or `landscape`.".into(),
                );
            }
            let platform = args["platform"].as_str().unwrap_or("");
            if platform.starts_with("android") || udid.starts_with("emulator-") {
                let rot = if orientation == "landscape" { "1" } else { "0" };
                run_cli_in(
                    &folder,
                    "adb",
                    &[
                        "-s".into(),
                        udid.into(),
                        "shell".into(),
                        "settings".into(),
                        "put".into(),
                        "system".into(),
                        "accelerometer_rotation".into(),
                        "0".into(),
                    ],
                )?;
                run_cli_in(
                    &folder,
                    "adb",
                    &[
                        "-s".into(),
                        udid.into(),
                        "shell".into(),
                        "settings".into(),
                        "put".into(),
                        "system".into(),
                        "user_rotation".into(),
                        rot.into(),
                    ],
                )?;
                crate::devices::simulators_extra::note_agent_simulator_action(
                    app,
                    udid,
                    agent_label,
                    "rotate",
                );
                Ok(json!({ "ok": true, "udid": udid, "orientation": orientation }))
            } else {
                Err("Rotating an iOS Simulator is not supported via the agent device.rotate tool yet; use the Simulator toolbar (serve-sim) instead.".into())
            }
        }
        ("ports", "forward") => {
            let host = args["host"].as_str().unwrap_or("");
            let remote_port = args["remotePort"]
                .as_u64()
                .and_then(|p| u16::try_from(p).ok())
                .ok_or("ports.forward requires `remotePort`.")?;
            let local_port = args["localPort"]
                .as_u64()
                .and_then(|p| u16::try_from(p).ok());
            let label = args["label"].as_str();
            let entry = crate::project::port_forward::start_port_forward(
                host,
                remote_port,
                local_port,
                label,
            )?;
            serde_json::to_value(entry).map_err(|e| e.to_string())
        }
        ("ports", "list") => {
            let list = crate::project::port_forward::list_port_forwards();
            serde_json::to_value(json!({ "ok": true, "forwards": list })).map_err(|e| e.to_string())
        }
        ("ports", "close") => {
            let id = args["id"].as_str().unwrap_or("");
            crate::project::port_forward::stop_port_forward(id)?;
            Ok(json!({ "ok": true, "closed": id }))
        }
        ("forge", "issue_list") => {
            let state = args["state"].as_str().unwrap_or("open");
            let limit = args["limit"].as_u64().unwrap_or(20).to_string();
            let out = run_cli_in(
                &folder,
                "gh",
                &[
                    "issue".into(),
                    "list".into(),
                    "--state".into(),
                    state.into(),
                    "--limit".into(),
                    limit,
                    "--json".into(),
                    "number,title,state,author,labels,url".into(),
                ],
            )?;
            let parsed: Value = serde_json::from_str(&out).unwrap_or_else(|_| json!(out));
            Ok(json!({ "ok": true, "issues": parsed }))
        }
        ("forge", "issue_get") => {
            let num = args["number"]
                .as_u64()
                .ok_or("forge.issue_get requires `number`.")?
                .to_string();
            let out = run_cli_in(
                &folder,
                "gh",
                &[
                    "issue".into(),
                    "view".into(),
                    num,
                    "--json".into(),
                    "number,title,body,state,author,labels,comments,url".into(),
                ],
            )?;
            let parsed: Value = serde_json::from_str(&out).unwrap_or_else(|_| json!(out));
            Ok(json!({ "ok": true, "issue": parsed }))
        }
        ("forge", "issue_create") => {
            let title = args["title"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("forge.issue_create requires `title`.")?;
            let mut cli = vec![
                "issue".into(),
                "create".into(),
                "--title".into(),
                title.to_owned(),
            ];
            if let Some(body) = args["body"].as_str() {
                cli.push("--body".into());
                cli.push(body.to_owned());
            }
            for label in args["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                cli.push("--label".into());
                cli.push(label.to_owned());
            }
            let out = run_cli_in(&folder, "gh", &cli)?;
            Ok(json!({ "ok": true, "url": out.trim() }))
        }
        ("forge", "issue_comment") => {
            let num = args["number"]
                .as_u64()
                .ok_or("forge.issue_comment requires `number`.")?
                .to_string();
            let body = args["body"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("forge.issue_comment requires `body`.")?;
            let out = run_cli_in(
                &folder,
                "gh",
                &[
                    "issue".into(),
                    "comment".into(),
                    num,
                    "--body".into(),
                    body.to_owned(),
                ],
            )?;
            Ok(json!({ "ok": true, "output": out.trim() }))
        }
        ("forge", "pr_list") => {
            let state = args["state"].as_str().unwrap_or("open");
            let limit = args["limit"].as_u64().unwrap_or(20).to_string();
            let out = run_cli_in(
                &folder,
                "gh",
                &[
                    "pr".into(),
                    "list".into(),
                    "--state".into(),
                    state.into(),
                    "--limit".into(),
                    limit,
                    "--json".into(),
                    "number,title,state,headRefName,baseRefName,author,url".into(),
                ],
            )?;
            let parsed: Value = serde_json::from_str(&out).unwrap_or_else(|_| json!(out));
            Ok(json!({ "ok": true, "pullRequests": parsed }))
        }
        ("forge", "pr_get") => {
            let num = args["number"]
                .as_u64()
                .ok_or("forge.pr_get requires `number`.")?
                .to_string();
            let out = run_cli_in(
                &folder,
                "gh",
                &[
                    "pr".into(),
                    "view".into(),
                    num,
                    "--json".into(),
                    "number,title,body,state,headRefName,baseRefName,reviews,statusCheckRollup,url"
                        .into(),
                ],
            )?;
            let parsed: Value = serde_json::from_str(&out).unwrap_or_else(|_| json!(out));
            Ok(json!({ "ok": true, "pullRequest": parsed }))
        }
        ("forge", "branch_push") => {
            let branch = word(args, "branch").ok_or("forge.branch_push requires `branch`.")?;
            if branch.starts_with('-') {
                return Err("A branch name can't start with a dash.".into());
            }
            if is_bot && is_protected_branch(&folder, branch) {
                return Err(format!(
                    "Bots can never push to protected branch `{branch}`."
                ));
            }
            let out = git(&folder, &["push", "-u", "origin", branch])?;
            Ok(json!({ "ok": true, "branch": branch, "output": out.trim() }))
        }
        ("forge", "pr_create_draft") => {
            let title = args["title"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("forge.pr_create_draft requires `title`.")?;
            let branch = word(args, "branch").ok_or("forge.pr_create_draft requires `branch`.")?;
            let mut cli = vec![
                "pr".into(),
                "create".into(),
                "--draft".into(),
                "--head".into(),
                branch.to_owned(),
                "--title".into(),
                title.to_owned(),
            ];
            if let Some(body) = args["body"].as_str() {
                cli.push("--body".into());
                cli.push(body.to_owned());
            }
            if let Some(base) = args["baseBranch"]
                .as_str()
                .or_else(|| args["base"].as_str())
                .filter(|s| !s.trim().is_empty())
            {
                cli.push("--base".into());
                cli.push(base.to_owned());
            }
            let out = run_cli_in(&folder, "gh", &cli)?;
            Ok(json!({ "ok": true, "draft": true, "url": out.trim() }))
        }
        ("forge", "pr_create") => {
            let title = args["title"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("forge.pr_create requires `title`.")?;
            let mut cli = vec![
                "pr".into(),
                "create".into(),
                "--title".into(),
                title.to_owned(),
            ];
            if let Some(body) = args["body"].as_str() {
                cli.push("--body".into());
                cli.push(body.to_owned());
            }
            if let Some(base) = args["base"].as_str().filter(|s| !s.trim().is_empty()) {
                cli.push("--base".into());
                cli.push(base.to_owned());
            }
            if is_bot || args["draft"].as_bool() == Some(true) {
                cli.push("--draft".into());
            }
            let out = run_cli_in(&folder, "gh", &cli)?;
            Ok(json!({ "ok": true, "url": out.trim() }))
        }
        ("forge", "pr_review") => {
            let num = args["number"]
                .as_u64()
                .ok_or("forge.pr_review requires `number`.")?
                .to_string();
            let event = args["event"].as_str().unwrap_or("comment");
            let flag = match event {
                "approve" => "--approve",
                "request-changes" => "--request-changes",
                _ => "--comment",
            };
            let mut cli = vec!["pr".into(), "review".into(), num, flag.into()];
            if let Some(body) = args["body"].as_str().filter(|s| !s.trim().is_empty()) {
                cli.push("--body".into());
                cli.push(body.to_owned());
            }
            let out = run_cli_in(&folder, "gh", &cli)?;
            Ok(json!({ "ok": true, "output": out.trim() }))
        }
        ("forge", "pr_merge") => {
            if is_bot {
                return Err("Bots are permanently prohibited from merging pull requests.".into());
            }
            let num = args["number"]
                .as_u64()
                .ok_or("forge.pr_merge requires `number`.")?
                .to_string();
            let method = match args["method"].as_str().unwrap_or("squash") {
                "merge" => "--merge",
                "rebase" => "--rebase",
                _ => "--squash",
            };
            let out = run_cli_in(
                &folder,
                "gh",
                &["pr".into(), "merge".into(), num, method.into()],
            )?;
            Ok(json!({ "ok": true, "output": out.trim() }))
        }
        _ => Err(format!("Unknown action `{action}` for domain `{domain}`.")),
    }
}

#[cfg(test)]
#[path = "native_domains_tests.rs"]
mod tests;
