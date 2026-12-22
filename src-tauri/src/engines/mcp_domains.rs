//! Route a unified Misty domain to its native tool or its SDK handler.
//! Both paths use the same LocalToolHost for permission checks and audit logs.
use super::*;
use crate::engines::{app_gateway, domain_router, recall};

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
    if name == "memory" && action == "recall" {
        let inner = json!({ "name": recall::RECALL, "arguments": strip_action(&args), "_meta": params["_meta"] });
        return Box::pin(call_tool(app, caller, &inner)).await;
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
            "delegate" | "delegate_task" | "task_status" | "wait"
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
    fn recall_is_answered_here_and_saved_memory_by_the_app() {
        let help = |action: &str, planning: bool| {
            domain_router::Catalog::fixture(planning)
                .help(&json!({"domain":"memory","action":action}))
        };
        assert!(help("recall", true).unwrap()["isError"].is_null());
        for action in ["list", "read", "save", "update", "delete"] {
            assert!(help(action, false).is_none(), "{action}");
        }
        for action in ["save", "update", "delete"] {
            assert_eq!(help(action, true).unwrap()["isError"], true, "{action}");
        }
    }
}
