//! Headless host implementations for ordinary-chat local actions migrated from the desktop app
//! (`files.*` extended ops, `device.*`, `worktree.settle`, `forge.{pr_create,pr_review,pr_merge}`,
//! `agents.{message,stop}`, and desktop-only tool bridging via `AppAsk::DesktopTool`).

use std::time::Duration;

use crate::tools::{DesktopAction, DeviceHostAction, FilesExtraAction};
use misty_core::protocol::agent_runs::AppAsk;
use serde_json::{json, Value};
use tokio::runtime::{Handle, RuntimeFlavor};

use crate::host::projects::open_files::Went;

use super::dispatch::str_field;
use super::{DispatchOutput, HostMcpRun, HostMcpServer, ImageAttachment, WINDOW_CLOSED_MESSAGE};

/// Copying a whole folder back or waiting for an outside-folder prompt takes the app a while.
const DESKTOP_TOOL_TIMEOUT: Duration = Duration::from_secs(540);

const OUTSIDE_WAITS: &str =
    "That is outside this chat's folders, and the person hasn't been asked. Misty has to be \
    open on this computer for the person to allow it. Nothing was done.";
const NOBODY_WAITS: &str = "The call was cancelled while the person was asked.";
/// The longest call that gets to the window whole.
const MOST_OUTSIDE: usize = 1_800_000;
const TOO_MUCH_OUTSIDE: &str =
    "That is too much to write outside this chat's folders in one call. Write it in them, \
    and put it there with files_copy. Nothing was done.";

/// The path itself, or the first of `name-2.png`, `name-3.png` and so on that isn't there yet.
fn free_name(path: std::path::PathBuf) -> std::path::PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    std::iter::once(path.clone())
        .chain((2..).map(|n| path.with_file_name(format!("{stem}-{n}.{ending}"))))
        .find(|path| path.symlink_metadata().is_err())
        .unwrap_or_else(|| path.clone())
}

fn validate_udid(raw: &str, default_booted: bool) -> Result<&str, String> {
    let trimmed = raw.trim();
    let udid = if trimmed.is_empty() {
        if default_booted {
            "booted"
        } else {
            return Err("Requires a valid device `udid`.".into());
        }
    } else {
        trimmed
    };
    if udid.starts_with('-')
        || udid.len() > 128
        || !udid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return Err("Invalid device `udid`.".into());
    }
    Ok(udid)
}

fn posix_single_quote(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('\'');
    for ch in raw.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

fn is_android_target(args: &Value, udid: &str) -> bool {
    str_field(args, "platform")
        .to_ascii_lowercase()
        .starts_with("android")
        || udid.starts_with("emulator-")
}

impl HostMcpServer {
    pub(super) fn exec_files_extra(
        &self,
        config: &HostMcpRun,
        action: FilesExtraAction,
        args: &Value,
        owner_approved: bool,
    ) -> Result<Value, String> {
        let tool = match action {
            FilesExtraAction::Search => "files.search",
            FilesExtraAction::Info => "files.info",
            FilesExtraAction::Stat => "files.stat",
            FilesExtraAction::Glob => "files.glob",
            FilesExtraAction::Grep => "files.grep",
            FilesExtraAction::SearchContent => "files.search_content",
            FilesExtraAction::CreateFolder => "files.create_folder",
            FilesExtraAction::Rename => "files.rename",
            FilesExtraAction::Copy => "files.copy",
            FilesExtraAction::Zip => "files.zip",
            FilesExtraAction::Extract => "files.extract",
        };
        self.files_tool(config, tool, args, owner_approved)
    }

    /// Every files tool. What is outside a chat's folders is asked for in the Misty window, which remembers the
    /// person's answer and notes each use. A Bot's folders come from its signed card, so it is never asked for.
    pub(super) fn files_tool(
        &self,
        config: &HostMcpRun,
        tool: &str,
        args: &Value,
        owner_approved: bool,
    ) -> Result<Value, String> {
        match self.run_folders(config).run(tool, args)? {
            Went::Done(done) => Ok(done),
            Went::Outside(call) => self.files_outside(config, tool, call, owner_approved),
        }
    }

    /// Runs in the thread of a call that may block, so it waits here for the person's answer.
    fn files_outside(
        &self,
        config: &HostMcpRun,
        tool: &str,
        call: Value,
        owner_approved: bool,
    ) -> Result<Value, String> {
        let window_open = self
            .control_opt()
            .is_some_and(|control| control.clients.apps() > 0);
        let runtime = Handle::try_current()
            .ok()
            .filter(|runtime| runtime.runtime_flavor() == RuntimeFlavor::MultiThread);
        let Some(runtime) = runtime.filter(|_| window_open) else {
            crate::host::mcp::mcp_call::note_unreachable();
            return Err(OUTSIDE_WAITS.to_owned());
        };
        if call.to_string().len() > MOST_OUTSIDE {
            return Err(TOO_MUCH_OUTSIDE.to_owned());
        }
        runtime.block_on(async {
            // HostMcpServer already cleared the permission gate; forward `owner_approved` while
            // `misty_core::files::agent_ask` on the app still prompts for any ungranted outside folder.
            let asked = self.ask_window(config, tool, call, owner_approved);
            tokio::pin!(asked);
            loop {
                tokio::select! {
                    biased;
                    answer = &mut asked => return answer.map(|done| done.data),
                    () = super::wait_caller_gone() => return Err(NOBODY_WAITS.to_owned()),
                    () = tokio::time::sleep(super::PROGRESS_HEARTBEAT) => {
                        super::report_progress("Waiting for the person to allow a place outside this chat's folders.")
                            .await;
                    }
                }
            }
        })
    }

    pub(super) fn exec_device_action(
        &self,
        config: &HostMcpRun,
        action: DeviceHostAction,
        args: &Value,
    ) -> Result<Value, String> {
        let run_cli = |program: &str, argv: &[&str]| -> Result<String, String> {
            let out = crate::host::terminal::noninteractive_process::command(program)
                .args(argv)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .map_err(|e| format!("Couldn't run `{program}`: {e}"))?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                return Err(if stderr.is_empty() {
                    format!("`{program}` exited with {}", out.status)
                } else {
                    stderr
                });
            }
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        };

        match action {
            DeviceHostAction::List => {
                let ios = run_cli("xcrun", &["simctl", "list", "devices", "available", "-j"])
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok());
                let android = run_cli("adb", &["devices", "-l"]).ok();
                Ok(json!({ "ok": true, "ios": ios, "android": android }))
            }
            DeviceHostAction::Boot => {
                let udid = validate_udid(str_field(args, "udid"), false)
                    .map_err(|_| "device.boot requires a valid `udid`.".to_owned())?;
                let out = run_cli("xcrun", &["simctl", "boot", udid])?;
                Ok(json!({ "ok": true, "udid": udid, "output": out.trim() }))
            }
            DeviceHostAction::OpenUrl => {
                let udid = validate_udid(str_field(args, "udid"), true)?;
                let url = str_field(args, "url");
                if url.is_empty() || url.starts_with('-') {
                    return Err("device.open_url requires a valid `url`.".into());
                }
                let out = run_cli("xcrun", &["simctl", "openurl", udid, url])?;
                Ok(json!({ "ok": true, "udid": udid, "url": url, "output": out.trim() }))
            }
            DeviceHostAction::Screenshot => {
                let udid = validate_udid(str_field(args, "udid"), true)?;
                let target = match str_field(args, "path") {
                    "" => {
                        let usual = self.resolve_write_path(config, "outputs/simulator.png")?;
                        free_name(usual)
                    }
                    path => self.resolve_write_path(config, path)?,
                };
                // It counts as looking at something, so it may add a picture and never replaces a file.
                if target.extension().is_none_or(|ending| ending != "png")
                    || target.symlink_metadata().is_ok()
                {
                    return Err("device.screenshot needs a new .png file as its `path`.".into());
                }
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let target_str = target.to_string_lossy().into_owned();
                let out = run_cli("xcrun", &["simctl", "io", udid, "screenshot", &target_str])?;
                Ok(json!({ "ok": true, "savedTo": target_str, "output": out.trim() }))
            }
            DeviceHostAction::Tap => {
                let udid = validate_udid(str_field(args, "udid"), true)?;
                let x = args["x"]
                    .as_i64()
                    .ok_or("device.tap requires integer `x`.")?;
                let y = args["y"]
                    .as_i64()
                    .ok_or("device.tap requires integer `y`.")?;
                if x < 0 || y < 0 {
                    return Err("Coordinates must be non-negative.".into());
                }
                let xs = x.to_string();
                let ys = y.to_string();
                if is_android_target(args, udid) {
                    let out = run_cli("adb", &["-s", udid, "shell", "input", "tap", &xs, &ys])?;
                    return Ok(
                        json!({ "ok": true, "udid": udid, "x": x, "y": y, "output": out.trim() }),
                    );
                }
                let out = run_cli("idb", &["ui", "tap", "--udid", udid, &xs, &ys])?;
                Ok(json!({ "ok": true, "udid": udid, "x": x, "y": y, "output": out.trim() }))
            }
            DeviceHostAction::Swipe => {
                let udid = validate_udid(str_field(args, "udid"), true)?;
                let x1 = args["x1"]
                    .as_i64()
                    .ok_or("device.swipe requires `x1`.")?
                    .to_string();
                let y1 = args["y1"]
                    .as_i64()
                    .ok_or("device.swipe requires `y1`.")?
                    .to_string();
                let x2 = args["x2"]
                    .as_i64()
                    .ok_or("device.swipe requires `x2`.")?
                    .to_string();
                let y2 = args["y2"]
                    .as_i64()
                    .ok_or("device.swipe requires `y2`.")?
                    .to_string();
                let dur = args["durationMs"]
                    .as_i64()
                    .unwrap_or(250)
                    .clamp(50, 5000)
                    .to_string();
                if is_android_target(args, udid) {
                    let out = run_cli(
                        "adb",
                        &[
                            "-s", udid, "shell", "input", "swipe", &x1, &y1, &x2, &y2, &dur,
                        ],
                    )?;
                    return Ok(json!({ "ok": true, "udid": udid, "output": out.trim() }));
                }
                let out = run_cli("idb", &["ui", "swipe", "--udid", udid, &x1, &y1, &x2, &y2])?;
                Ok(json!({ "ok": true, "udid": udid, "output": out.trim() }))
            }
            DeviceHostAction::TypeText => {
                let udid = validate_udid(str_field(args, "udid"), true)?;
                let text = args["text"].as_str().unwrap_or("");
                if text.is_empty() || text.len() > 2048 {
                    return Err("device.type_text requires `text` (1-2048 chars).".into());
                }
                if text.chars().any(char::is_control) {
                    return Err("device.type_text cannot contain control characters.".into());
                }
                if is_android_target(args, udid) {
                    // `adb shell` joins arguments for `/system/bin/sh -c`; POSIX-single-quoting
                    // guarantees shell metacharacters cannot execute on the Android device.
                    let escaped = posix_single_quote(&text.replace(' ', "%s"));
                    let out = run_cli("adb", &["-s", udid, "shell", "input", "text", &escaped])?;
                    return Ok(json!({ "ok": true, "udid": udid, "output": out.trim() }));
                }
                let out = run_cli("idb", &["ui", "text", "--udid", udid, text])?;
                Ok(json!({ "ok": true, "udid": udid, "output": out.trim() }))
            }
            DeviceHostAction::Rotate => {
                let udid = validate_udid(str_field(args, "udid"), true)?;
                let orientation = str_field(args, "orientation").to_ascii_lowercase();
                if orientation != "portrait" && orientation != "landscape" {
                    return Err(
                        "device.rotate requires `orientation` ('portrait' or 'landscape').".into(),
                    );
                }
                if is_android_target(args, udid) {
                    let rot = if orientation == "landscape" { "1" } else { "0" };
                    let _ = run_cli(
                        "adb",
                        &[
                            "-s",
                            udid,
                            "shell",
                            "settings",
                            "put",
                            "system",
                            "accelerometer_rotation",
                            "0",
                        ],
                    );
                    let out = run_cli(
                        "adb",
                        &[
                            "-s",
                            udid,
                            "shell",
                            "settings",
                            "put",
                            "system",
                            "user_rotation",
                            rot,
                        ],
                    )?;
                    return Ok(
                        json!({ "ok": true, "udid": udid, "orientation": orientation, "output": out.trim() }),
                    );
                }
                Err("device.rotate is not supported for iOS Simulator via xcrun simctl; rotate the Simulator window directly.".into())
            }
            DeviceHostAction::PortsForward => {
                let host = str_field(args, "host");
                let remote_port = args["remotePort"]
                    .as_u64()
                    .and_then(|p| u16::try_from(p).ok())
                    .filter(|&p| p >= 1024)
                    .ok_or("ports.forward requires `remotePort` between 1024 and 65535.")?;
                let local_port = match args.get("localPort") {
                    None | Some(Value::Null) => None,
                    Some(v) => Some(
                        v.as_u64()
                            .and_then(|p| u16::try_from(p).ok())
                            .filter(|&p| p >= 1024)
                            .ok_or("ports.forward requires `localPort` between 1024 and 65535.")?,
                    ),
                };
                let label = args.get("label").and_then(Value::as_str);
                let entry = misty_core::project::port_forward::start_port_forward(
                    host,
                    remote_port,
                    local_port,
                    label,
                )?;
                Ok(json!({
                    "ok": true,
                    "id": entry.id,
                    "host": entry.host,
                    "remotePort": entry.remote_port,
                    "localPort": entry.local_port,
                    "localUrl": entry.local_url,
                    "forward": entry,
                }))
            }
            DeviceHostAction::PortsList => {
                let forwards = misty_core::project::port_forward::list_port_forwards();
                Ok(json!({
                    "ok": true,
                    "forwards": forwards,
                }))
            }
            DeviceHostAction::PortsClose => {
                let id = str_field(args, "id");
                misty_core::project::port_forward::stop_port_forward(id)?;
                Ok(json!({ "ok": true, "closed": id }))
            }
        }
    }

    /// Bridges desktop-app-managed actions (`orchestration.*` and desktop-only `files.{reveal,tag,history,restore}`)
    /// to the open Misty desktop app via `AppAsk::DesktopTool`. Returns `WINDOW_CLOSED_MESSAGE` whenever
    /// Misty isn't open on this computer, and never returns an empty result.
    pub(super) async fn exec_desktop_tool(
        &self,
        config: &HostMcpRun,
        action: DesktopAction,
        args: &Value,
        owner_approved: bool,
    ) -> Result<DispatchOutput, String> {
        let (tool, sub_action) = action.desktop_tool_and_action();
        let mut payload = args.clone();
        if tool.starts_with("files.") {
            payload = self.run_folders(config).written_out(tool, args)?;
        }
        if let Some(sub) = sub_action {
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("action".to_owned(), json!(sub));
            } else {
                payload = json!({ "action": sub });
            }
        }
        self.ask_window(config, tool, payload, owner_approved).await
    }

    /// Hands a call to the open Misty window, which decides about it with its own rules.
    async fn ask_window(
        &self,
        config: &HostMcpRun,
        tool: &str,
        payload: Value,
        owner_approved: bool,
    ) -> Result<DispatchOutput, String> {
        let Some(control) = self
            .control_opt()
            .filter(|control| control.clients.apps() > 0)
        else {
            crate::host::mcp::mcp_call::note_unreachable();
            return Err(WINDOW_CLOSED_MESSAGE.to_owned());
        };
        let account = {
            let a = control.account_id();
            if a.trim().is_empty() {
                self.trust_ref().map(|t| t.account()).unwrap_or_default()
            } else {
                a
            }
        };
        let ask = AppAsk::DesktopTool {
            account,
            run_id: config.job_id.clone(),
            tool: tool.to_owned(),
            arguments: payload,
            approved: owner_approved,
        };
        let structured = control
            .app_calls
            .ask_structured(&control.clients, &ask, DESKTOP_TOOL_TIMEOUT)
            .await?;
        let images = structured
            .images
            .into_iter()
            .map(|img| ImageAttachment {
                data_base64: img.data_base64,
                mime_type: img.mime_type,
            })
            .collect();
        let data = match structured.data {
            Value::Null => json!({ "ok": true, "tool": tool }),
            Value::Object(ref map) if map.is_empty() => json!({ "ok": true, "tool": tool }),
            other => other,
        };
        Ok(DispatchOutput::with_images(data, images))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::mcp::mcp_proxy::McpProxy;
    use crate::host::remote::remote_control::tests::device_on;
    use crate::host::stand_in_app::StandInApp;
    use crate::tools::{BotCardScope, CallerKind, PermissionMode};
    use std::path::Path;
    use std::process::Command;
    use std::sync::Arc;

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .output()
            .expect("git must run");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    async fn spawn_perm_mock() -> String {
        use axum::{
            http::header,
            routing::{get, post},
            Router,
        };
        let app = Router::new()
            .route(
                "/me/runs/document",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json")],
                        json!({
                            "page": "my_work",
                            "version": "v1",
                            "rules": {
                                "read": "yes",
                                "edit": "yes",
                                "create": "yes",
                                "trash": "yes",
                                "run_commands": "yes"
                            }
                        })
                        .to_string(),
                    )
                }),
            )
            .route(
                "/me/runs/check",
                post(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json")],
                        json!({
                            "decision": "yes",
                            "reason": "",
                            "version": "v1",
                            "space_name": "Harbor",
                            "from": []
                        })
                        .to_string(),
                    )
                }),
            );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        format!("http://127.0.0.1:{}", addr.port())
    }

    fn chat_run(
        token: &str,
        job_id: &str,
        folder: &Path,
        mode: PermissionMode,
        api_base: Option<String>,
    ) -> HostMcpRun {
        HostMcpRun {
            run_token: token.to_owned(),
            job_id: job_id.to_owned(),
            bot_id: String::new(),
            session_id: "chat-session-1".to_owned(),
            provider: "claude".to_owned(),
            caller: CallerKind::OrdinaryChat,
            mode,
            card: BotCardScope {
                allowed_projects: vec![folder.to_string_lossy().into_owned()],
                ..BotCardScope::default()
            },
            daily_minutes_limit: 0,
            daily_usd_limit_cents: 0,
            run_pass_token: "mrp_test_chat".to_owned(),
            api_base,
            active_job: None,
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: "user".to_owned(),
            parent_job_id: String::new(),
            family_id: String::new(),
            depth: 0,
            inside_ask_turn: false,
        }
    }

    /// A project the owner linked is still outside a chat that works somewhere else.
    #[tokio::test]
    async fn a_chat_reaches_another_project_only_through_a_question() {
        let dir = tempfile::tempdir().unwrap();
        let (own, other) = (dir.path().join("own"), dir.path().join("other"));
        for repo in [&own, &other] {
            std::fs::create_dir_all(repo).unwrap();
            std::fs::write(repo.join("notes.txt"), "the pepper word\n").unwrap();
            std::fs::write(repo.join(".env"), "KEY=pepper\n").unwrap();
            git(repo, &["init", "-b", "main"]);
            git(repo, &["add", "-f", "."]);
            git(repo, &["commit", "-m", "init"]);
        }
        let server = HostMcpServer::default();
        let api_base = spawn_perm_mock().await;
        let tok = "hmcp_two_projects";
        server.register_run(chat_run(
            tok,
            "run-two",
            &own,
            PermissionMode::Bypass,
            Some(api_base),
        ));
        server.configure_chat_run(tok, false, false, "spc_1".into());
        let call = async |tool: &str, args: Value| server.call_tool(tok, tool, &args, false).await;
        call("permissions_read", json!({ "page": "my_work" })).await;

        let search = |project: &Path| json!({ "projectId": project, "query": "pepper" });
        let mine = call("projects_search", search(&own)).await;
        assert_eq!(mine["isError"], false, "{mine}");
        let mine = mine.to_string();
        assert!(
            mine.contains("notes.txt") && !mine.contains(".env"),
            "{mine}"
        );

        let theirs = call("projects_search", search(&other)).await;
        assert_eq!(theirs["isError"], true, "{theirs}");
        assert!(theirs.to_string().contains(OUTSIDE_WAITS), "{theirs}");
        let push = json!({ "projectId": other, "branch": "feature-1" });
        let pushed = call("forge_branch_push", push).await;
        assert_eq!(pushed["isError"], true, "{pushed}");
        assert!(pushed.to_string().contains("not authorized"), "{pushed}");
    }

    /// Taking a picture counts as looking at something, so it never replaces a file, also in Plan mode.
    #[tokio::test]
    async fn a_screenshot_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("README.md"), "keep me").unwrap();
        std::fs::write(dir.path().join("logo.png"), "keep me").unwrap();
        let server = HostMcpServer::default();
        let tok = "hmcp_pictures";
        let api_base = spawn_perm_mock().await;
        server.register_run(chat_run(
            tok,
            "run-pictures",
            dir.path(),
            PermissionMode::Bypass,
            Some(api_base),
        ));
        server.configure_chat_run(tok, true, false, String::new());
        for path in ["README.md", "logo.png", "new.sh"] {
            let said = server
                .call_tool(tok, "device_screenshot", &json!({ "path": path }), false)
                .await;
            assert_eq!(said["isError"], true, "{said}");
            assert!(said.to_string().contains("new .png"), "{said}");
        }
        let taken = dir.path().join("logo.png");
        assert_eq!(free_name(taken.clone()), dir.path().join("logo-2.png"));
        std::fs::write(dir.path().join("logo-2.png"), "").unwrap();
        assert_eq!(free_name(taken), dir.path().join("logo-3.png"));
    }

    /// A chat keeps its tool token, so a call that goes on after Stop finds the next run there.
    #[test]
    fn a_call_never_gets_the_pass_of_the_next_run() {
        let server = HostMcpServer::default();
        let run = |id: &str, pass: &str| {
            let mut run = chat_run("hmcp_same", id, Path::new("/"), PermissionMode::Ask, None);
            run.run_pass_token = pass.to_owned();
            run
        };
        let first = run("run-1", "mrp_first");
        server.register_run(first.clone());
        server.update_run_pass(&first, "mrp_first_again".to_owned());
        assert_eq!(server.current_run_pass(&first), "mrp_first_again");
        let second = run("run-2", "mrp_second");
        server.register_run(second.clone());
        assert_eq!(server.current_run_pass(&first), "mrp_first");
        server.update_run_pass(&first, "mrp_first_late".to_owned());
        assert_eq!(server.current_run_pass(&second), "mrp_second");
    }

    #[tokio::test]
    async fn ordinary_chat_works_with_window_closed_across_local_areas_and_refuses_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("project");
        let outside = dir.path().join("outside.txt");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(&outside, "secret-outside").unwrap();
        std::fs::write(repo.join("README.md"), "hello repo\n").unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["add", "README.md"]);
        git(&repo, &["commit", "-m", "init"]);

        let api_base = spawn_perm_mock().await;
        let server = HostMcpServer::default();
        let tok = "hmcp_chat_closed_test";
        server.register_run(chat_run(
            tok,
            "run-chat-1",
            &repo,
            PermissionMode::Bypass,
            Some(api_base),
        ));
        server.configure_chat_run(tok, false, false, "spc_1".into());

        // 1. tools/list exposes separate named tools across chat areas and omits browser when off.
        let tools = server.list_tools_for(tok);
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        for expected in [
            "permissions_read",
            "files_read",
            "files_write",
            "files_edit",
            "files_glob",
            "files_grep",
            "files_search",
            "files_stat",
            "files_rename",
            "files_copy",
            "files_trash",
            "files_places",
            "worktree_list",
            "worktree_status",
            "worktree_create",
            "worktree_settle",
            "worktree_remove",
            "forge_pr_create",
            "forge_pr_review",
            "device_list",
            "agents_list",
            "agents_stop",
            "agents_message",
            "spaces_info",
            "teams_task_list",
            "library_save",
            "memory_recall",
            "calendar_read",
            "pages_list",
            "app_navigate",
            "theme_set",
            "preview_open",
            "orchestration_run-create",
        ] {
            assert!(names.contains(&expected), "missing chat tool: {expected}");
        }
        assert!(
            !names.contains(&"browser_open"),
            "browser_open must be omitted when browser_enabled = false"
        );
        let browser_refused = server
            .call_tool(
                tok,
                "browser_open",
                &json!({ "url": "https://example.com" }),
                false,
            )
            .await;
        assert_eq!(browser_refused["isError"], true);

        // 2. Plan mode offers ONLY read-only tools and refuses writes.
        server.configure_chat_run(tok, true, false, "spc_1".into());
        let plan_tools = server.list_tools_for(tok);
        let plan_names: Vec<&str> = plan_tools
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(plan_names.contains(&"files_read"));
        assert!(!plan_names.contains(&"files_write"));
        assert!(!plan_names.contains(&"worktree_create"));
        let plan_write = server
            .call_tool(
                tok,
                "files_write",
                &json!({ "path": "notes.txt", "content": "nope" }),
                false,
            )
            .await;
        assert_eq!(plan_write["isError"], true);
        server.configure_chat_run(tok, false, false, "spc_1".into());

        // 3. files.* works with window_open = false inside granted folder and refuses escapes.
        // First call permissions_read({ page: "my_work" }) as required by read_first.
        let perm = server
            .call_tool(
                tok,
                "permissions_read",
                &json!({ "page": "my_work" }),
                false,
            )
            .await;
        assert_eq!(perm["isError"], false, "permissions_read failed: {perm}");

        let written = server
            .call_tool(
                tok,
                "files_write",
                &json!({ "path": "sub/notes.txt", "content": "alpha beta\ngamma\n" }),
                false,
            )
            .await;
        assert_eq!(written["isError"], false, "files_write failed: {written}");

        let edited = server
            .call_tool(
                tok,
                "files_edit",
                &json!({ "path": "sub/notes.txt", "oldText": "beta", "newText": "BETA" }),
                false,
            )
            .await;
        assert_eq!(edited["isError"], false, "files_edit failed: {edited}");

        let read_back = server
            .call_tool(
                tok,
                "files_read",
                &json!({ "path": "sub/notes.txt" }),
                false,
            )
            .await;
        assert_eq!(read_back["isError"], false);
        assert!(read_back["structuredContent"]["content"]
            .as_str()
            .unwrap_or("")
            .contains("alpha BETA"));

        let globbed = server
            .call_tool(
                tok,
                "files_glob",
                &json!({ "path": ".", "pattern": "**/*.txt" }),
                false,
            )
            .await;
        assert_eq!(globbed["isError"], false, "files_glob failed: {globbed}");
        assert!(globbed["structuredContent"]["matches"]
            .as_array()
            .is_some_and(|a| a
                .iter()
                .any(|m| m.as_str().unwrap_or("").ends_with("notes.txt"))));

        let grepped = server
            .call_tool(
                tok,
                "files_grep",
                &json!({ "path": ".", "pattern": "BETA" }),
                false,
            )
            .await;
        assert_eq!(grepped["isError"], false, "files_grep failed: {grepped}");
        assert!(!grepped["structuredContent"]["hits"]
            .as_array()
            .unwrap()
            .is_empty());

        let stat_res = server
            .call_tool(
                tok,
                "files_stat",
                &json!({ "path": "sub/notes.txt" }),
                false,
            )
            .await;
        assert_eq!(stat_res["isError"], false, "files_stat failed: {stat_res}");
        assert_eq!(stat_res["structuredContent"]["kind"], "file");

        let copied = server
            .call_tool(
                tok,
                "files_copy",
                &json!({ "paths": ["sub/notes.txt"], "to": "sub/copy.txt" }),
                false,
            )
            .await;
        assert_eq!(copied["isError"], false, "files_copy failed: {copied}");

        let renamed = server
            .call_tool(
                tok,
                "files_rename",
                &json!({ "path": "sub/copy.txt", "name": "renamed.txt" }),
                false,
            )
            .await;
        assert_eq!(renamed["isError"], false, "files_rename failed: {renamed}");

        let trashed = server
            .call_tool(
                tok,
                "files_trash",
                &json!({ "path": "sub/renamed.txt" }),
                false,
            )
            .await;
        assert_eq!(trashed["isError"], false, "files_trash failed: {trashed}");

        let places = server
            .call_tool(tok, "files_places", &json!({}), false)
            .await;
        assert_eq!(places["isError"], false);

        for escape in ["../outside.txt", "/etc/hosts"] {
            let escaped = server
                .call_tool(tok, "files_read", &json!({ "path": escape }), false)
                .await;
            assert_eq!(escaped["isError"], true, "escape must fail: {escape}");
        }

        // 4. worktree.* works on a real git repo with window_open = false.
        let wt_list = server
            .call_tool(tok, "worktree_list", &json!({}), false)
            .await;
        assert_eq!(wt_list["isError"], false, "worktree_list failed: {wt_list}");

        // The person let agents make worktrees without being asked each time.
        use misty_core::project::repo_scripts::{write_agent_worktree_policy, AgentWorktreePolicy};
        write_agent_worktree_policy(AgentWorktreePolicy::Allow).unwrap();
        let proj = repo.to_string_lossy().into_owned();
        let wt_create = server
            .call_tool(
                tok,
                "worktree_create",
                &json!({ "projectId": proj, "branch": "feat/chat-wt" }),
                false,
            )
            .await;
        assert_eq!(
            wt_create["isError"], false,
            "worktree_create failed: {wt_create}"
        );
        let wt_path = wt_create["structuredContent"]["path"]
            .as_str()
            .unwrap()
            .to_owned();

        let wt_status = server
            .call_tool(tok, "worktree_status", &json!({ "path": wt_path }), false)
            .await;
        assert_eq!(
            wt_status["isError"], false,
            "worktree_status failed: {wt_status}"
        );

        let wt_settle = server
            .call_tool(
                tok,
                "worktree_settle",
                &json!({ "projectId": proj, "path": wt_path }),
                false,
            )
            .await;
        assert_eq!(
            wt_settle["isError"], false,
            "worktree_settle failed: {wt_settle}"
        );

        let wt_remove = server
            .call_tool(tok, "worktree_remove", &json!({ "path": wt_path }), false)
            .await;
        assert_eq!(
            wt_remove["isError"], false,
            "worktree_remove failed: {wt_remove}"
        );

        // 5. Window-only, desktop-only, and visible browser tools return WINDOW_CLOSED_MESSAGE
        // when window_open = false (never empty).
        server.configure_chat_run(tok, false, true, "spc_1".into());
        assert!(server
            .list_tools_for(tok)
            .iter()
            .any(|t| t["name"] == "browser_open"));
        for (tool, args) in [
            ("app_navigate", json!({ "page": "work" })),
            ("theme_set", json!({ "theme": "dark" })),
            ("preview_open", json!({ "url": "http://localhost:3000" })),
            ("orchestration_run-create", json!({ "objective": "Plan" })),
            ("files_reveal", json!({ "path": "README.md" })),
            ("browser_open", json!({ "url": "https://example.com" })),
        ] {
            let res = server.call_tool(tok, tool, &args, false).await;
            assert_eq!(res["isError"], true, "{tool} must fail with window closed");
            assert_eq!(
                res["structuredContent"]["status"], "unavailable",
                "{tool} status: {res}"
            );
            assert_eq!(
                res["content"][0]["text"], WINDOW_CLOSED_MESSAGE,
                "{tool} message: {res}"
            );
        }
    }

    /// A chat in `project`, beside a folder it wasn't given.
    async fn chat_beside(dir: &Path, token: &str) -> (HostMcpServer, std::path::PathBuf) {
        let root = std::fs::canonicalize(dir).unwrap();
        for folder in ["project", "away"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
            std::fs::write(root.join(folder).join("a.txt"), folder).unwrap();
        }
        let server = HostMcpServer::default();
        server.register_run(chat_run(
            token,
            "run-chat-files",
            &root.join("project"),
            PermissionMode::Bypass,
            Some(spawn_perm_mock().await),
        ));
        server.configure_chat_run(token, false, false, "spc_1".into());
        let read = server
            .call_tool(
                token,
                "permissions_read",
                &json!({ "page": "my_work" }),
                false,
            )
            .await;
        assert_eq!(read["isError"], false, "{read}");
        (server, root)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_path_outside_a_chats_folders_waits_for_an_open_window() {
        let dir = tempfile::tempdir().unwrap();
        let tok = "hmcp_chat_outside_closed";
        let (server, root) = chat_beside(dir.path(), tok).await;
        let away = root.join("away/a.txt");
        for (tool, args) in [
            ("files_read", json!({ "path": away })),
            ("files_write", json!({ "path": away, "content": "mine" })),
            (
                "files_copy",
                json!({ "paths": ["a.txt"], "to": root.join("away") }),
            ),
        ] {
            let refused = server.call_tool(tok, tool, &args, false).await;
            assert_eq!(refused["isError"], true, "{tool}: {refused}");
            assert_eq!(
                refused["structuredContent"]["status"], "unavailable",
                "{refused}"
            );
            let why = refused["content"][0]["text"].as_str().unwrap();
            assert!(why.contains("Misty has to be open"), "{why}");
        }
        assert_eq!(std::fs::read_to_string(&away).unwrap(), "away");
        assert_eq!(std::fs::read_dir(root.join("away")).unwrap().count(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_path_outside_a_chats_folders_is_asked_for_in_the_open_window() {
        let dir = tempfile::tempdir().unwrap();
        let tok = "hmcp_chat_outside_open";
        let (server, root) = chat_beside(dir.path(), tok).await;
        let host_dir = tempfile::tempdir().unwrap();
        let (remote, _settings, _clients) = device_on(
            host_dir.path(),
            Handle::current(),
            "https://misty.test",
            "owner_1",
        );
        server.attach_control(Arc::downgrade(&remote));
        let app = StandInApp::open(&remote, 1, |ask| match ask {
            AppAsk::DesktopTool { tool, .. } if tool == "files.read" => {
                Ok(json!({ "content": "from the app" }).to_string())
            }
            _ => Err("The person said no.".to_owned()),
        });

        // What is in the chat's own folder never goes to the app.
        let own = server
            .call_tool(tok, "files_read", &json!({ "path": "a.txt" }), false)
            .await;
        assert_eq!(own["structuredContent"]["content"], "project", "{own}");
        assert!(app.asks().is_empty());

        let away = root.join("away/a.txt");
        let read = server
            .call_tool(tok, "files_read", &json!({ "path": away }), false)
            .await;
        assert_eq!(read["isError"], false, "{read}");
        assert_eq!(read["structuredContent"]["content"], "from the app");
        // Both paths are written out, so the app takes them for the same places.
        let copy = json!({ "paths": ["a.txt"], "to": root.join("away") });
        let refused = server.call_tool(tok, "files_copy", &copy, false).await;
        assert_eq!(refused["isError"], true, "{refused}");
        assert!(refused["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("The person said no."));
        assert_eq!(std::fs::read_dir(root.join("away")).unwrap().count(), 1);
        // One that is too long to get there says so, instead of waiting for an answer.
        let long = json!({ "path": away, "content": "a".repeat(MOST_OUTSIDE) });
        let refused = server.call_tool(tok, "files_write", &long, false).await;
        assert!(refused.to_string().contains("files_copy"), "{refused}");

        let asks = app.asks();
        assert_eq!(asks.len(), 2);
        for (ask, (tool, arguments)) in asks.iter().zip([
            ("files.read", json!({ "path": away })),
            (
                "files.copy",
                json!({ "paths": [root.join("project/a.txt")], "to": root.join("away") }),
            ),
        ]) {
            let AppAsk::DesktopTool {
                run_id,
                tool: asked,
                arguments: with,
                approved,
                ..
            } = ask
            else {
                panic!("the app was asked for something else: {ask:?}");
            };
            assert_eq!((run_id.as_str(), asked.as_str()), ("run-chat-files", tool));
            assert_eq!(with, &arguments);
            assert!(!approved, "the app decides this one itself");
        }

        // No answer opens these, so nobody is asked.
        std::fs::write(root.join("away/.env"), "token").unwrap();
        for path in [root.join("away/.env"), root.join("away/id_rsa")] {
            let refused = server
                .call_tool(tok, "files_read", &json!({ "path": path }), false)
                .await;
            assert_eq!(refused["isError"], true, "{refused}");
        }
        assert_eq!(app.asks().len(), 2);
    }

    /// The app's own files tools get the paths a chat wrote short, in full.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_apps_history_is_asked_for_by_the_whole_path() {
        let dir = tempfile::tempdir().unwrap();
        let tok = "hmcp_chat_history";
        let (server, root) = chat_beside(dir.path(), tok).await;
        let host_dir = tempfile::tempdir().unwrap();
        let (remote, _settings, _clients) = device_on(
            host_dir.path(),
            Handle::current(),
            "https://misty.test",
            "owner_1",
        );
        server.attach_control(Arc::downgrade(&remote));
        let app = StandInApp::open(&remote, 1, |_| Ok(json!({ "versions": [] }).to_string()));
        let edit = json!({ "path": "a.txt", "oldText": "project", "newText": "changed" });
        let edited = server.call_tool(tok, "files_edit", &edit, false).await;
        assert_eq!(edited["isError"], false, "{edited}");
        let asked = server
            .call_tool(tok, "files_history", &json!({ "path": "a.txt" }), true)
            .await;
        assert_eq!(asked["isError"], false, "{asked}");
        let path = root.join("project/a.txt");
        let AppAsk::DesktopTool { arguments, .. } = &app.asks()[0] else {
            panic!("the app was asked for something else");
        };
        assert_eq!(arguments["path"], json!(path));
        // What the app's history reads for that path.
        let kept = misty_core::files::versions::list(&path);
        assert_eq!(kept.len(), 1);
        assert_eq!(
            edited["structuredContent"]["earlierVersion"],
            json!(kept[0].id)
        );
        assert_eq!(
            misty_core::files::versions::bytes_of(&path, kept[0].id).unwrap(),
            b"project"
        );
    }

    #[tokio::test]
    async fn mcp_proxy_enforces_bearer_token_loopback_host_and_revocation() {
        let dir = tempfile::tempdir().unwrap();
        let server = Arc::new(HostMcpServer::default());
        let tok_a = "hmcp_auth_run_a_1234567890abcdef";
        let tok_b = "hmcp_auth_run_b_1234567890abcdef";
        server.register_run(chat_run(
            tok_a,
            "run-a",
            dir.path(),
            PermissionMode::Ask,
            None,
        ));
        server.register_run(chat_run(
            tok_b,
            "run-b",
            dir.path(),
            PermissionMode::Ask,
            None,
        ));

        let proxy = McpProxy::default();
        proxy.attach_host_server(Arc::clone(&server));
        let port = proxy.port(0).await.unwrap();
        let url = format!("http://127.0.0.1:{port}/mcp");
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let init_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "1.0" }
            }
        })
        .to_string();
        let list_body = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        })
        .to_string();

        // Missing or non-Bearer auth is refused with 401.
        let r_none = client
            .post(&url)
            .body(init_body.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(r_none.status(), reqwest::StatusCode::UNAUTHORIZED);

        for bad in ["Bearer ", &format!("Basic {tok_a}"), tok_a] {
            let r = client
                .post(&url)
                .header("Authorization", bad)
                .body(init_body.clone())
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), reqwest::StatusCode::UNAUTHORIZED, "{bad}");
        }

        // Browser Origin header is refused with 403.
        let r_origin = client
            .post(&url)
            .header("Origin", "https://evil.example")
            .header("Authorization", format!("Bearer {tok_a}"))
            .body(init_body.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(r_origin.status(), reqwest::StatusCode::FORBIDDEN);

        // Non-loopback Host header is refused with 403.
        let r_host = client
            .post(&url)
            .header("Host", "evil.example")
            .header("Authorization", format!("Bearer {tok_a}"))
            .body(init_body.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(r_host.status(), reqwest::StatusCode::FORBIDDEN);

        // Valid Bearer token succeeds over real Streamable HTTP (`initialize` + `tools/list`).
        let r_init = client
            .post(&url)
            .header("Authorization", format!("Bearer {tok_a}"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .body(init_body.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(r_init.status(), reqwest::StatusCode::OK);
        let session_a = r_init
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        assert!(
            !session_a.is_empty(),
            "rmcp initialize must return mcp-session-id"
        );

        let r_ok = client
            .post(&url)
            .header("Authorization", format!("Bearer {tok_a}"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("Mcp-Session-Id", &session_a)
            .body(list_body.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(r_ok.status(), reqwest::StatusCode::OK);
        let listed_text = r_ok.text().await.unwrap();
        assert!(
            listed_text.contains("files_read"),
            "valid Bearer token must list files_read: {listed_text}"
        );

        // Revoking run A immediately invalidates token A while token B keeps working.
        server.unregister_run(tok_a);
        let r_revoked = client
            .post(&url)
            .header("Authorization", format!("Bearer {tok_a}"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("Mcp-Session-Id", &session_a)
            .body(list_body.clone())
            .send()
            .await
            .unwrap();
        let revoked_text = r_revoked.text().await.unwrap();
        assert!(
            !revoked_text.contains("files_read"),
            "revoked token must not list tools: {revoked_text}"
        );
        // Nothing of a finished run stays open, however many runs there are.
        let closed = async {
            while server.open_connections().await > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), closed)
            .await
            .expect("a finished run's connection closes");

        let r_init_b = client
            .post(&url)
            .header("Authorization", format!("Bearer {tok_b}"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .body(init_body)
            .send()
            .await
            .unwrap();
        assert_eq!(r_init_b.status(), reqwest::StatusCode::OK);
        let session_b = r_init_b
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
            .unwrap()
            .to_owned();
        let r_b = client
            .post(&url)
            .header("Authorization", format!("Bearer {tok_b}"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("Mcp-Session-Id", &session_b)
            .body(list_body)
            .send()
            .await
            .unwrap();
        assert_eq!(r_b.status(), reqwest::StatusCode::OK);
        let listed_b = r_b.text().await.unwrap();
        assert!(
            listed_b.contains("files_read"),
            "active run B token must keep working: {listed_b}"
        );
    }
}
