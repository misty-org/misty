//! Route a unified Misty domain to its native tool or its SDK handler.
//! Both paths use the same LocalToolHost for permission checks and audit logs.
use super::*;
use crate::engines::{agent_memory, app_gateway, domain_router, recall, space_claims};

#[derive(Debug, PartialEq, Eq)]
enum MemoryRoute {
    Recall,
    Native(&'static str),
    Channel,
}

fn memory_route(action: &str, args: &Value) -> Result<MemoryRoute, &'static str> {
    let has = |keys: &[&str]| keys.iter().any(|key| args.get(key).is_some());
    let channel = matches!(
        action,
        "channel_list" | "channel_read" | "channel_write" | "channel_delete" | "list" | "delete"
    ) || (matches!(action, "read" | "write") && args.get("channelId").is_some());
    if channel {
        if args["channelId"]
            .as_str()
            .is_none_or(|id| id.trim().is_empty())
        {
            return Err("Channel memory requires a channelId in this run's Space.");
        }
        if has(&["topic", "title", "body", "hook", "tags", "find", "replace"])
            || args["scope"] == "agent"
        {
            return Err("Channel memory takes Markdown files. Use a topic action without channelId for agent memory.");
        }
        return Ok(MemoryRoute::Channel);
    }
    if has(&["channelId", "owner", "name", "content", "expectedVersion"]) || args["scope"] == "user"
    {
        return Err("Use channel_list, channel_read, channel_write or channel_delete with a channelId for channel files.");
    }
    if action == "recall" {
        return Ok(MemoryRoute::Recall);
    }
    if action == "space_claims" {
        return Ok(MemoryRoute::Native(space_claims::SPACE_CLAIMS));
    }
    agent_memory::domain_wire(action)
        .map(MemoryRoute::Native)
        .ok_or("Unknown memory action. Call help with domain memory for available actions.")
}

pub(super) async fn dispatch(
    app: &AppHandle,
    caller: &Caller,
    name: &str,
    params: &Value,
    wire: Option<&str>,
) -> Value {
    let args = params["arguments"].clone();
    if name == "help" {
        let catalog = domain_router::Catalog::for_run(app, &caller.run_id).await;
        if let Some(handled) = catalog.help(&args) {
            return handled;
        }
    }
    let action = domain_router::sdk_action(&args);
    let strip_action = |val: &Value| -> Value {
        let mut obj = val.as_object().cloned().unwrap_or_default();
        obj.remove("action");
        Value::Object(obj)
    };
    let call_id = wire
        .map(str::to_string)
        .unwrap_or_else(|| format!("mcp_{}", uuid::Uuid::new_v4().simple()));

    // Rust-native domains: files, integrations, memory, apps, and hybrid agents actions
    if name == "files" {
        if action.is_empty() {
            return tool_error("Missing required field \"action\" for files.".into());
        }
        let wire_name = format!("files_{action}");
        if !files_offered(app, &wire_name) {
            return tool_error(format!("files.{action} is not enabled in this session."));
        }
        return run(
            app,
            caller,
            call_id,
            format!("files.{action}"),
            strip_action(&args),
        )
        .await;
    }
    if name == "integrations" {
        if action.is_empty() {
            return tool_error("Missing required field \"action\" for integrations.".into());
        }
        return run(
            app,
            caller,
            call_id,
            format!("integration.{action}"),
            strip_action(&args),
        )
        .await;
    }
    if name == "apps" {
        let gateway_name = match action {
            "list" => app_gateway::APPS_LIST,
            "tools" => app_gateway::APP_TOOLS,
            "call" => app_gateway::APP_CALL,
            _ => {
                return tool_error(format!(
                    "Unknown action \"{action}\" for apps. Available: list, tools, call."
                ))
            }
        };
        return app_gateway::call(
            app,
            &caller.run_id,
            call_id,
            gateway_name,
            &strip_action(&args),
        )
        .await;
    }
    if name == "memory" {
        match memory_route(action, &args) {
            Err(reason) => return tool_error(reason.to_owned()),
            Ok(MemoryRoute::Recall) => {
                let inner = json!({ "name": recall::RECALL, "arguments": strip_action(&args), "_meta": params["_meta"] });
                return Box::pin(call_tool(app, caller, &inner)).await;
            }
            Ok(MemoryRoute::Native(wire)) => {
                let Some(internal) = agent_memory::internal_name(&caller.run_id, wire)
                    .or_else(|| space_claims::internal_name(&caller.run_id, wire))
                else {
                    return tool_error("Memory is not available in this run.".into());
                };
                return run(
                    app,
                    caller,
                    call_id,
                    internal.to_string(),
                    strip_action(&args),
                )
                .await;
            }
            Ok(MemoryRoute::Channel) => {
                return run(
                    app,
                    caller,
                    call_id,
                    domain_router::internal_name("memory"),
                    args,
                )
                .await;
            }
        }
    }
    if name == "orchestration" {
        use crate::engines::runs::{is_live, request_of};
        let id = caller.run_id.as_str();
        let Some(request) = request_of(id) else {
            return tool_error("No active local run.".into());
        };
        if !is_live(id) || request["hosted"] == true || domain_router::orchestration_schema(action).is_none() {
            return tool_error("This local orchestration action is unavailable.".into());
        }
        if action == "worker-stop" {
            let Some(worker) = args["workerId"].as_str() else {
                return tool_error("Supply a workerId.".into());
            };
            if !is_live(worker) || !request_of(worker).is_some_and(|child| owns_worker(id, &request, &child)) {
                return tool_error("No live worker belongs to this local parent.".into());
            }
        }
        return run(app, caller, call_id, "agent.orchestration".to_owned(), args).await;
    }
    if name == "agents" && action == "task_stop" {
        use crate::engines::runs::{is_live, request_of};
        let parent = caller.run_id.as_str();
        let Some(id) = args["taskId"].as_str().filter(|id| {
            id.starts_with("invocation_")
                && *id != parent
                && args.as_object().is_some_and(|fields| fields.len() == 2)
        }) else {
            return tool_error("Supply only a delegated taskId.".into());
        };
        // No caller-supplied ownership fields and no access to arbitrary run control.
        if !is_live(parent)
            || !is_live(id)
            || !request_of(parent)
                .zip(request_of(id))
                .is_some_and(|(p, c)| owns_worker(parent, &p, &c))
        {
            return tool_error("No live task belongs to this run with that ID.".into());
        }
        return run(
            app,
            caller,
            call_id,
            "agent.stop".to_string(),
            json!({ "taskId": id }),
        )
        .await;
    }
    if name == "agents"
        && matches!(
            action,
            "delegate" | "delegate_task" | "task_status" | "wait" | "message_send" | "inbox_read"
        )
    {
        let (internal, mapped_input) = match action {
            "delegate" | "delegate_task" => {
                let Some(input) = delegation_input(action, &args) else {
                    return tool_error("Give one goal or a batch of one to three tasks. Put model choices inside each task.".into());
                };
                ("agent.delegate".to_string(), input)
            }
            "wait" | "task_status" => ("agent.wait".to_string(), strip_action(&args)),
            "message_send" => {
                let Some(input) = project_note_input(&args) else {
                    return tool_error(
                        "Give one agent in this Project as to and a note in body. Use only one of body or text.".into(),
                    );
                };
                ("mailbox.send".to_string(), input)
            }
            "inbox_read" => ("mailbox.read".to_string(), strip_action(&args)),
            _ => unreachable!(),
        };
        return run(app, caller, call_id, internal, mapped_input).await;
    }

    if matches!(name, "worktree" | "device" | "forge") {
        return handle_native_t3_domain(caller, name, action, &args).await;
    }

    // SDK / frontend-backed domains (docs, sheets, slides, canvas, whiteboard, spaces, library, projects, agents CRUD, app, help)
    let input = match domain_router::hydrate_local_upload(&caller.run_id, name, args) {
        Ok(hydrated) => hydrated,
        Err(message) => return tool_error(message),
    };
    run(
        app,
        caller,
        call_id,
        domain_router::internal_name(name),
        input,
    )
    .await
}

async fn run(
    app: &AppHandle,
    caller: &Caller,
    call_id: String,
    name: String,
    input: Value,
) -> Value {
    let host = AppToolHost { app: app.clone() };
    let outcome = host
        .call(LocalToolCall {
            run_id: caller.run_id.clone(),
            call_id,
            turn: 0,
            name,
            input,
        })
        .await;
    match outcome {
        LocalToolOutcome::Result(value) => result_content(value),
        LocalToolOutcome::Rejected { code, message } => json!({
            "isError": true,
            "content": [{ "type": "text", "text": format!("{message} ({code})") }],
        }),
    }
}

// agents.message_send advertises body. Older callers and the native Project
// mailbox use text. Never interpret a Team destination or choose between two notes.
fn project_note_input(args: &Value) -> Option<Value> {
    if args.as_object()?.keys().any(|key| {
        !matches!(key.as_str(), "action" | "to" | "body" | "text" | "reply_to")
    }) {
        return None;
    }
    let to = args["to"].as_str()?;
    let text = match (args.get("body"), args.get("text")) {
        (Some(value), None) | (None, Some(value)) => value.as_str()?,
        _ => return None,
    };
    if to.trim().is_empty() || text.trim().is_empty() {
        return None;
    }
    let mut note = json!({ "to": to, "text": text });
    if let Some(reply) = args.get("reply_to") {
        let id = reply.as_i64().filter(|id| *id > 0)?;
        note["reply_to"] = json!(id);
    }
    Some(note)
}

// Preserve the batch advertised by help(agents, delegate) and the original
// single-goal alias. Never coerce a malformed choice into a default engine.
fn delegation_input(action: &str, args: &Value) -> Option<Value> {
    let fields = ["goal", "context", "engine", "model", "effort", "output_schema"];
    let browser = match args.get("browser") {
        None => true,
        Some(value) => value.as_bool()?,
    };
    let tasks = if let Some(batch) = args.get("tasks") {
        if action != "delegate" || fields.iter().any(|field| args.get(*field).is_some()) {
            return None;
        }
        batch.as_array()?.clone()
    } else {
        let mut task = json!({});
        for key in fields {
            if let Some(value) = args.get(key) {
                task[key] = value.clone();
            }
        }
        vec![task]
    };
    if !(1..=3).contains(&tasks.len()) || !tasks.iter().all(|task| {
        task.as_object().is_some_and(|obj| obj.keys().all(|key| fields.contains(&key.as_str())))
            && task["goal"].as_str().is_some_and(|goal| !goal.trim().is_empty())
    }) {
        return None;
    }
    Some(json!({ "tasks": tasks, "browser": browser }))
}

pub(crate) fn owns_worker(id: &str, parent: &Value, child: &Value) -> bool {
    !id.is_empty()
        && parent["account"].as_str().is_some_and(|a| !a.trim().is_empty())
        && parent["account"] == child["account"]
        && parent["agent_id"] == child["agent_id"]
        && parent["space_id"] == child["space_id"]
        && parent["parent_run_id"].as_str().unwrap_or("").is_empty()
        && parent["delegated_from"].as_str().unwrap_or("").is_empty()
        && parent["trigger"] != "delegated"
        && parent["hosted"] != true
        && child["hosted"] != true
        && child["trigger"] == "delegated"
        && child["parent_run_id"] == id
        && child["delegated_from"] == id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_note_maps_advertised_body_and_legacy_text_to_native_mail() {
        let help = domain_router::Catalog::fixture(false)
            .help(&json!({"domain":"agents","action":"message_send"}))
            .unwrap();
        let schema: Value =
            serde_json::from_str(help["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(schema["inputSchema"]["required"], json!(["to", "body"]));
        assert_eq!(
            project_note_input(&json!({"action":"message_send","to":"Ada","body":"First\nSecond"})),
            Some(json!({"to":"Ada","text":"First\nSecond"}))
        );
        assert_eq!(
            project_note_input(&json!({"action":"message_send","to":"Ada","text":"ok","reply_to":7})),
            Some(json!({"to":"Ada","text":"ok","reply_to":7}))
        );
    }

    #[test]
    fn project_note_refuses_ambiguous_or_misdirected_requests() {
        for input in [
            json!({"to":"Ada","body":"first","text":"second"}),
            json!({"to":"Ada","body":"same","text":"same"}),
            json!({"to":"Ada","body":null,"text":"legacy"}),
            json!({"to":"Ada","body":"hi","channelId":"general"}),
            json!({"to":"Ada","body":"hi","from_agent_id":"other"}),
            json!({"to":"Ada","body":"hi","reply_to":0}),
            json!({"to":"Ada","body":"hi","reply_to":"7"}),
            json!({"to":"Ada","body":42}),
            json!({"to":"Ada","text":" "}),
            json!({"to":"Ada"}),
            json!({"to":" ","body":"hi"}),
        ] {
            assert!(project_note_input(&input).is_none());
        }
    }

    #[test]
    fn delegate_forwards_every_choice_and_preserves_explicit_browser_opt_out() {
        let args = json!({"tasks":[{"goal":"Build","engine":"claude"},
            {"goal":"Check","engine":"codex","model":"gpt","effort":"high"}],"browser":false});
        assert_eq!(delegation_input("delegate", &args), Some(args.clone()));
        assert!(delegation_input("delegate_task", &args).is_none());
        assert_eq!(delegation_input("delegate_task", &json!({"goal":"Look","effort":"low"})),
            Some(json!({"tasks":[{"goal":"Look","effort":"low"}],"browser":true})));
        for invalid in [
            json!({"tasks":[]}), json!({"tasks":[{"goal":"x"}],"goal":"y"}),
            json!({"tasks":[{"goal":"x","permission_mode":"bypass"}]}),
            json!({"goal":"x","browser":"false"}), json!({"tasks":[null]}),
        ] {
            assert!(delegation_input("delegate", &invalid).is_none());
        }
    }

    #[test]
    fn only_the_owning_top_level_run_can_stop_a_local_child() {
        let p = json!({"account":"owner", "agent_id":"agent", "space_id":"a"});
        let c = json!({"account":"owner", "agent_id":"agent", "space_id":"a",
            "trigger":"delegated", "delegated_from":"p", "parent_run_id":"p"});
        assert!(owns_worker("p", &p, &c));
        assert!(!owns_worker("other", &p, &c));
        for field in ["account", "agent_id", "space_id", "trigger", "delegated_from", "parent_run_id"] {
            let mut other = c.clone();
            other[field] = json!("other");
            assert!(!owns_worker("p", &p, &other));
        }
        let mut hosted = c.clone();
        hosted["hosted"] = json!(true);
        assert!(!owns_worker("p", &p, &hosted));
        let mut nested = p.clone();
        nested["parent_run_id"] = json!("another");
        assert!(!owns_worker("p", &nested, &c));
    }

    #[test]
    fn preserves_topic_actions_and_routes_only_explicit_channel_requests_to_the_sdk() {
        use MemoryRoute::*;
        assert_eq!(
            memory_route("recall", &json!({"query":"weekly"})),
            Ok(Recall)
        );
        for wire in agent_memory::WIRE_NAMES {
            let action = wire.strip_prefix("memory_").unwrap_or(wire);
            assert_eq!(memory_route(action, &json!({})), Ok(Native(wire)));
        }
        assert_eq!(
            memory_route(
                "write",
                &json!({"scope":"space","title":"topic","body":"text"})
            ),
            Ok(Native(agent_memory::MEMORY_WRITE))
        );
        for verb in ["list", "read", "write", "delete"] {
            for action in [verb.to_owned(), format!("channel_{verb}")] {
                assert_eq!(
                    memory_route(&action, &json!({"channelId":"ch"})),
                    Ok(Channel)
                );
            }
        }
    }

    #[test]
    fn malformed_or_mixed_memory_inputs_have_no_fallback() {
        for (action, args) in [
            ("channel_read", json!({"topic":"private"})),
            (
                "write",
                json!({"channelId":"ch","title":"private","body":"text"}),
            ),
            (
                "write",
                json!({"channelId":"ch","name":"x.md","scope":"agent"}),
            ),
            ("read", json!({"channelId":" "})),
            ("read", json!({"name":"x.md"})),
            ("read", json!({"channelId":null})),
            ("channel_write", json!({"name":"x.md","content":"text"})),
            ("forget", json!({"topic":"private","channelId":"ch"})),
            ("recall", json!({"channelId":"ch","query":"private"})),
            ("channel_unknown", json!({"channelId":"ch"})),
        ] {
            assert!(memory_route(action, &args).is_err(), "{action}: {args}");
        }
    }

    #[test]
    fn help_and_plan_expose_exact_native_schemas_and_delegate_file_details_to_the_sdk() {
        let help = |action: &str, planning: bool| {
            domain_router::Catalog::fixture(planning)
                .help(&json!({"domain":"memory","action":action}))
        };
        let body = |value: Value| {
            serde_json::from_str::<Value>(value["content"][0]["text"].as_str().unwrap()).unwrap()
        };
        for (action, required) in [
            ("write", json!(["title", "body"])),
            ("edit", json!(["topic"])),
            ("forget", json!(["topic"])),
        ] {
            assert_eq!(
                body(help(action, false).unwrap())["inputSchema"]["required"],
                required
            );
            assert_eq!(help(action, true).unwrap()["isError"], true);
        }
        assert_eq!(
            body(help("read", true).unwrap())["inputSchema"]["properties"]["topic"]["type"],
            "string"
        );
        for action in [
            "channel_list",
            "channel_read",
            "channel_write",
            "channel_delete",
        ] {
            assert!(help(action, false).is_none());
        }
        assert_eq!(help("channel_delete", true).unwrap()["isError"], true);
        let listed = body(help("", true).unwrap());
        let actions = listed["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            actions,
            [
                "recall",
                "read",
                "space_claims",
                "channel_list",
                "channel_read"
            ]
        );
        let tools = domain_router::Catalog::fixture(true).tools;
        let memory = tools.iter().find(|t| t["name"] == "memory").unwrap();
        assert_eq!(
            memory["inputSchema"]["properties"]["action"]["enum"],
            json!(actions)
        );
        assert_eq!(memory["annotations"]["readOnlyHint"], true);
        assert!(memory["inputSchema"]["properties"].get("tags").is_none());
        let tools = domain_router::Catalog::fixture(false).tools;
        let memory = tools.iter().find(|t| t["name"] == "memory").unwrap();
        assert_eq!(
            memory["inputSchema"]["properties"]["tags"]["items"]["type"],
            "string"
        );
    }
}
