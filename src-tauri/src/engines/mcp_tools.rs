use super::*;

pub(super) fn wire_name(name: &str) -> String {
    name.replace('.', "_")
}

pub(super) fn is_space_tool(name: &str) -> bool {
    SPACE_TOOLS.iter().any(|family| name.starts_with(family))
}

pub(super) fn files_offered(app: &AppHandle, name: &str) -> bool {
    crate::files::agent_paths::tools::offered(app, name)
}

pub(super) fn is_browser_tool(name: &str) -> bool {
    BROWSER_TOOLS.contains(&name)
}

pub(super) fn offered_tool(tool: &Value) -> Value {
    let name = tool["name"].as_str().unwrap_or("");
    let mut offered = json!({
        "name": wire_name(name),
        "description": tool["description"],
        "inputSchema": tool["inputSchema"],
        "annotations": tool["annotations"],
    });
    if name == "screen.open" {
        offered["description"] = json!(SCREEN_OPEN);
        if let Some(properties) = offered["inputSchema"]["properties"].as_object_mut() {
            properties.remove("target");
        }
    }
    if name == "browser.run" {
        offered["description"] = json!(format!(
            "{}{SAVE_AS_HINT}",
            tool["description"].as_str().unwrap_or("")
        ));
        if let Some(properties) = offered["inputSchema"]["properties"].as_object_mut() {
            properties.insert(
                SAVE_AS.into(),
                json!({
                    "type": "string",
                    "minLength": 1,
                    "maxLength": 200,
                    "description": "A file in your working folder to write the program's return value to.",
                }),
            );
        }
    }
    offered
}

pub(super) fn save_path(
    folder: &std::path::Path,
    name: &str,
) -> Result<std::path::PathBuf, String> {
    let relative = std::path::Path::new(name.trim());
    let inside = !name.trim().is_empty()
        && relative
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
    if !inside {
        return Err(format!(
            "saveAs must name a file inside your working folder, such as \"outputs/data.json\"; \
{name:?} doesn't. Nothing was run."
        ));
    }
    Ok(folder.join(relative))
}

pub(super) fn save_value(path: &std::path::Path, output: &mut Value) -> Result<(), String> {
    let saved = match &output["value"] {
        Value::Null => output["notes"].clone(),
        value => value.clone(),
    };
    let text = match &saved {
        Value::String(text) => text.clone(),
        value => serde_json::to_string_pretty(value).unwrap_or_default(),
    };
    let failed = |error: std::io::Error| {
        format!(
            "The program ran, but Misty couldn't write {}: {error}",
            path.display()
        )
    };
    if let Some(parent) = path.parent() {
        ::files::fs::create_dir_all(parent).map_err(failed)?;
    }
    ::files::fs::write(path, &text).map_err(failed)?;
    let preview: String = text.chars().take(SAVED_PREVIEW_CHARS).collect();
    output["value"] = json!({
        "savedTo": path.display().to_string(),
        "bytes": text.len(),
        "preview": preview,
        "previewCut": preview.len() < text.len(),
    });
    Ok(())
}

pub(super) fn image_block(url: &str) -> Option<Value> {
    let (media_type, data) = url.strip_prefix("data:")?.split_once(";base64,")?;
    media_type
        .starts_with("image/")
        .then(|| json!({ "type": "image", "data": data, "mimeType": media_type }))
}

pub(in crate::engines) fn result_content(mut value: Value) -> Value {
    let mut pictures = Vec::new();
    if let Some(image) = value.get_mut("image").and_then(Value::as_object_mut) {
        if let Some(block) = image
            .get("dataUrl")
            .and_then(Value::as_str)
            .and_then(image_block)
        {
            image.remove("dataUrl");
            pictures.push(block);
        }
    }
    if let Some(captures) = value
        .get_mut("displayCaptures")
        .and_then(Value::as_array_mut)
    {
        for capture in captures.iter_mut() {
            let Some(block) = capture["dataUrl"].as_str().and_then(image_block) else {
                continue;
            };
            pictures.push(json!({
                "type": "text",
                "text": format!(
                    "{} screenshot: {} x {} pixels, top-left origin",
                    capture["name"].as_str().unwrap_or("Screen"),
                    capture["width"],
                    capture["height"],
                ),
            }));
            pictures.push(block);
            if let Some(fields) = capture.as_object_mut() {
                fields.remove("dataUrl");
            }
        }
    }
    let mut content = vec![json!({ "type": "text", "text": value.to_string() })];
    content.extend(pictures);
    json!({ "content": content })
}

pub(in crate::engines) fn tool_error(text: String) -> Value {
    json!({ "isError": true, "content": [{ "type": "text", "text": text }] })
}

pub(super) fn space_tools() -> &'static Vec<Value> {
    static TOOLS: LazyLock<Vec<Value>> = LazyLock::new(|| {
        let catalog: Vec<Value> = serde_json::from_str(CATALOG).unwrap_or_default();
        let mut tools: Vec<Value> = catalog
            .iter()
            .filter(|tool| {
                tool["name"]
                    .as_str()
                    .is_some_and(|name| is_space_tool(name) || is_browser_tool(name))
            })
            .map(offered_tool)
            .collect();
        tools.push(json!({
            "name": ASK_MISTY,
            "description": "Hand a task to Misty's own agent, which works on its own in the \
background. State the finished result fully: it does not see this conversation. Waits up to about four minutes, then returns what is still \
running so you can call misty_wait.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["goal"],
                "properties": {
                    "goal": { "type": "string", "minLength": 1, "maxLength": 4000 },
                    "context": {
                        "type": "string",
                        "maxLength": 8000,
                        "description": "Facts, URLs or constraints it needs.",
                    },
                },
            },
        }));
        tools.push(json!({
            "name": MISTY_WAIT,
            "description": "Wait up to about four minutes for work handed to Misty with ask_misty, \
        and return its state and answer.",
            "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} },
        }));
        tools
    });
    &TOOLS
}

pub(crate) fn is_misty_wire_name(name: &str) -> bool {
    crate::engines::domain_router::is_domain_tool(name)
        || space_tools()
            .iter()
            .filter_map(|offered| offered["name"].as_str())
            .any(|offered| offered == name)
        || crate::engines::agent_memory::WIRE_NAMES.contains(&name)
        || crate::engines::space_claims::WIRE_NAMES.contains(&name)
        || crate::engines::agent_mailbox::WIRE_NAMES.contains(&name)
        || crate::artifacts::tools::WIRE_NAMES.contains(&name)
        || name == crate::engines::recall::RECALL
        || crate::engines::app_gateway::is_gateway(name)
        || is_gateway(name)
}

pub(crate) fn names_misty_tool(tool: &str) -> bool {
    let prefix = format!("mcp__{}__", crate::config::mcp::MISTY_SERVER_NAME);
    tool.strip_prefix(&prefix).is_some_and(is_misty_wire_name)
}

pub(super) fn misty_call(name: &str, arguments: Value) -> Option<(String, Value)> {
    if name == ASK_MISTY {
        let mut task = json!({ "goal": arguments["goal"] });
        if let Some(context) = arguments["context"]
            .as_str()
            .filter(|text| !text.is_empty())
        {
            task["context"] = json!(context);
        }
        return Some((
            "agent.delegate".into(),
            json!({ "tasks": [task], "browser": true }),
        ));
    }
    if name == MISTY_WAIT {
        return Some(("agent.wait".into(), json!({})));
    }
    let catalog: Vec<Value> = serde_json::from_str(CATALOG).unwrap_or_default();
    catalog.iter().find_map(|tool| {
        let known = tool["name"].as_str()?;
        if !(is_space_tool(known) || is_browser_tool(known)) || wire_name(known) != name {
            return None;
        }
        let mut input = arguments.clone();
        if known == "screen.open" {
            if let Some(fields) = input.as_object_mut() {
                fields.remove("target");
            }
        }
        Some((known.to_string(), input))
    })
}

pub(super) const MISTY_TOOLS: &str = "misty_tools";
pub(super) const MISTY_CALL: &str = "misty_call";

const AREAS: [(&str, &[&str], &str); 4] = [
    (
        "computer",
        &["files_"],
        "files on this device and the places Files reaches: list, find, read, write, move, versions",
    ),
    (
        "space",
        &["space_", "file_", "media_", "item_", "search_", "message_", "thread_"],
        "the Space: its people, its Files, threads, messages and search",
    ),
    ("projects", &["project_", "task_"], "the Space's projects and their tasks"),
    (
        "integrations",
        &["integration_"],
        "the apps the person connected, such as Notion, Linear or Gmail",
    ),
];

pub(super) fn area_of(wire: &str) -> Option<&'static str> {
    AREAS
        .iter()
        .find(|(_, prefixes, _)| prefixes.iter().any(|prefix| wire.starts_with(prefix)))
        .map(|(area, _, _)| *area)
}

pub(super) fn is_gateway(name: &str) -> bool {
    name == MISTY_TOOLS || name == MISTY_CALL
}

pub(super) fn gateway_tools() -> Vec<Value> {
    let areas: Vec<&str> = AREAS.iter().map(|(area, _, _)| *area).collect();
    let about: Vec<String> = AREAS
        .iter()
        .map(|(area, _, what)| format!("{area} ({what})"))
        .collect();
    vec![
        json!({
            "name": MISTY_TOOLS,
            "description": format!(
                "List one area of Misty's tools, each with its input schema: {}. Call one with misty_call.",
                about.join(", ")
            ),
            "inputSchema": {
                "type": "object",
                "properties": { "area": { "type": "string", "enum": areas } },
                "required": ["area"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": MISTY_CALL,
            "description": "Call one of Misty's tools listed by misty_tools, with input matching its input schema.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tool": { "type": "string", "description": "The tool's name from misty_tools." },
                    "input": { "type": "object", "description": "The tool's input, matching its input schema." }
                },
                "required": ["tool"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": false }
        }),
    ]
}

fn run_cli_in(folder: &std::path::Path, program: &str, args: &[String]) -> Result<String, String> {
    let output = std::process::Command::new(program)
        .args(args)
        .current_dir(folder)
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

pub(super) async fn handle_native_t3_domain(
    caller: &Caller,
    domain: &str,
    action: &str,
    args: &Value,
) -> Value {
    let Some(folder) = crate::engines::runs::folder_of(&caller.run_id) else {
        return tool_error(format!("{domain}.{action} requires a working folder for this run."));
    };
    let domain = domain.to_owned();
    let action = action.to_owned();
    let args = args.clone();
    let result = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        match (domain.as_str(), action.as_str()) {
            ("worktree", "list") => {
                let out = run_cli_in(&folder, "git", &["worktree".into(), "list".into(), "--porcelain".into()])?;
                Ok(json!({ "ok": true, "output": out }))
            }
            ("worktree", "status") => {
                let target = args["path"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| folder.clone());
                let out = run_cli_in(&target, "git", &["status".into(), "--short".into(), "--branch".into()])?;
                Ok(json!({ "ok": true, "path": target.display().to_string(), "status": out }))
            }
            ("worktree", "create") => {
                let branch = args["branch"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("worktree.create requires `branch`.")?;
                let base = args["base"].as_str().map(str::trim).filter(|s| !s.is_empty());
                let cfg = crate::project::misty_json::read_config(&folder.to_string_lossy())?;
                let prefixed = match cfg.as_ref().and_then(|c| c.worktree.branch_prefix.as_deref()) {
                    Some(prefix) if !branch.starts_with(prefix) => format!("{prefix}{branch}"),
                    _ => branch.to_owned(),
                };
                let wt_path = match args["path"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(custom) => std::path::PathBuf::from(custom),
                    None => {
                        let base_dir = cfg
                            .as_ref()
                            .and_then(|c| c.worktree.directory.as_deref())
                            .map(|d| folder.join(d))
                            .unwrap_or_else(|| folder.join(".worktrees"));
                        let safe_name = prefixed.replace('/', "-");
                        base_dir.join(safe_name)
                    }
                };
                let mut git_args = vec![
                    "worktree".into(),
                    "add".into(),
                    "-b".into(),
                    prefixed.clone(),
                    wt_path.to_string_lossy().into_owned(),
                ];
                if let Some(base) = base {
                    git_args.push(base.to_owned());
                }
                let out = run_cli_in(&folder, "git", &git_args)?;
                let hooks = crate::project::misty_json::apply_worktree_create_hooks(&folder, &wt_path)?;
                Ok(json!({
                    "ok": true,
                    "branch": prefixed,
                    "path": wt_path.display().to_string(),
                    "output": out,
                    "hooks": hooks,
                }))
            }
            ("worktree", "settle") => {
                let path = args["path"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("worktree.settle requires `path`.")?;
                let wt_path = std::path::PathBuf::from(path);
                let hooks = crate::project::misty_json::apply_worktree_settle_hooks(&folder, &wt_path)?;
                Ok(json!({ "ok": true, "path": path, "hooks": hooks }))
            }
            ("worktree", "remove") => {
                let path = args["path"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("worktree.remove requires `path`.")?;
                let out = run_cli_in(&folder, "git", &["worktree".into(), "remove".into(), "--force".into(), path.to_owned()])?;
                Ok(json!({ "ok": true, "path": path, "output": out }))
            }
            ("device", "list") => {
                let ios = run_cli_in(&folder, "xcrun", &["simctl".into(), "list".into(), "devices".into(), "available".into(), "-j".into()])
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok());
                let android = run_cli_in(&folder, "adb", &["devices".into(), "-l".into()]).ok();
                Ok(json!({ "ok": true, "ios": ios, "android": android }))
            }
            ("device", "boot") => {
                let udid = args["udid"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("device.boot requires `udid`.")?;
                let out = run_cli_in(&folder, "xcrun", &["simctl".into(), "boot".into(), udid.to_owned()])?;
                Ok(json!({ "ok": true, "udid": udid, "output": out }))
            }
            ("device", "open_url") => {
                let udid = args["udid"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("booted");
                let url = args["url"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("device.open_url requires `url`.")?;
                let out = run_cli_in(&folder, "xcrun", &["simctl".into(), "openurl".into(), udid.to_owned(), url.to_owned()])?;
                Ok(json!({ "ok": true, "udid": udid, "url": url, "output": out }))
            }
            ("device", "screenshot") => {
                let udid = args["udid"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("booted");
                let rel = args["path"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("outputs/simulator.png");
                let target = save_path(&folder, rel)?;
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let out = run_cli_in(
                    &folder,
                    "xcrun",
                    &["simctl".into(), "io".into(), udid.to_owned(), "screenshot".into(), target.to_string_lossy().into_owned()],
                )?;
                Ok(json!({ "ok": true, "savedTo": target.display().to_string(), "output": out }))
            }
            ("forge", "issue_list") => {
                let state = args["state"].as_str().unwrap_or("open");
                let limit = args["limit"].as_u64().unwrap_or(20).to_string();
                let out = run_cli_in(&folder, "gh", &["issue".into(), "list".into(), "--state".into(), state.into(), "--limit".into(), limit, "--json".into(), "number,title,state,author,labels,url".into()])?;
                let parsed: Value = serde_json::from_str(&out).unwrap_or_else(|_| json!(out));
                Ok(json!({ "ok": true, "issues": parsed }))
            }
            ("forge", "issue_get") => {
                let num = args["number"].as_u64().ok_or("forge.issue_get requires `number`.")?.to_string();
                let out = run_cli_in(&folder, "gh", &["issue".into(), "view".into(), num, "--json".into(), "number,title,body,state,author,labels,comments,url".into()])?;
                let parsed: Value = serde_json::from_str(&out).unwrap_or_else(|_| json!(out));
                Ok(json!({ "ok": true, "issue": parsed }))
            }
            ("forge", "issue_create") => {
                let title = args["title"].as_str().filter(|s| !s.trim().is_empty()).ok_or("forge.issue_create requires `title`.")?;
                let mut cli = vec!["issue".into(), "create".into(), "--title".into(), title.to_owned()];
                if let Some(body) = args["body"].as_str() {
                    cli.push("--body".into());
                    cli.push(body.to_owned());
                }
                for label in args["labels"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    cli.push("--label".into());
                    cli.push(label.to_owned());
                }
                let out = run_cli_in(&folder, "gh", &cli)?;
                Ok(json!({ "ok": true, "url": out.trim() }))
            }
            ("forge", "issue_comment") => {
                let num = args["number"].as_u64().ok_or("forge.issue_comment requires `number`.")?.to_string();
                let body = args["body"].as_str().filter(|s| !s.trim().is_empty()).ok_or("forge.issue_comment requires `body`.")?;
                let out = run_cli_in(&folder, "gh", &["issue".into(), "comment".into(), num, "--body".into(), body.to_owned()])?;
                Ok(json!({ "ok": true, "output": out.trim() }))
            }
            ("forge", "pr_list") => {
                let state = args["state"].as_str().unwrap_or("open");
                let limit = args["limit"].as_u64().unwrap_or(20).to_string();
                let out = run_cli_in(&folder, "gh", &["pr".into(), "list".into(), "--state".into(), state.into(), "--limit".into(), limit, "--json".into(), "number,title,state,headRefName,baseRefName,author,url".into()])?;
                let parsed: Value = serde_json::from_str(&out).unwrap_or_else(|_| json!(out));
                Ok(json!({ "ok": true, "pullRequests": parsed }))
            }
            ("forge", "pr_get") => {
                let num = args["number"].as_u64().ok_or("forge.pr_get requires `number`.")?.to_string();
                let out = run_cli_in(&folder, "gh", &["pr".into(), "view".into(), num, "--json".into(), "number,title,body,state,headRefName,baseRefName,reviews,statusCheckRollup,url".into()])?;
                let parsed: Value = serde_json::from_str(&out).unwrap_or_else(|_| json!(out));
                Ok(json!({ "ok": true, "pullRequest": parsed }))
            }
            ("forge", "pr_create") => {
                let title = args["title"].as_str().filter(|s| !s.trim().is_empty()).ok_or("forge.pr_create requires `title`.")?;
                let mut cli = vec!["pr".into(), "create".into(), "--title".into(), title.to_owned()];
                if let Some(body) = args["body"].as_str() {
                    cli.push("--body".into());
                    cli.push(body.to_owned());
                }
                if let Some(base) = args["base"].as_str().filter(|s| !s.trim().is_empty()) {
                    cli.push("--base".into());
                    cli.push(base.to_owned());
                }
                if args["draft"].as_bool() == Some(true) {
                    cli.push("--draft".into());
                }
                let out = run_cli_in(&folder, "gh", &cli)?;
                Ok(json!({ "ok": true, "url": out.trim() }))
            }
            ("forge", "pr_review") => {
                let num = args["number"].as_u64().ok_or("forge.pr_review requires `number`.")?.to_string();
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
                let num = args["number"].as_u64().ok_or("forge.pr_merge requires `number`.")?.to_string();
                let method = match args["method"].as_str().unwrap_or("squash") {
                    "merge" => "--merge",
                    "rebase" => "--rebase",
                    _ => "--squash",
                };
                let out = run_cli_in(&folder, "gh", &["pr".into(), "merge".into(), num, method.into()])?;
                Ok(json!({ "ok": true, "output": out.trim() }))
            }
            _ => Err(format!("Unknown action `{action}` for domain `{domain}`.")),
        }
    })
    .await
    .unwrap_or_else(|err| Err(err.to_string()));

    match result {
        Ok(value) => result_content(value),
        Err(message) => tool_error(message),
    }
}
