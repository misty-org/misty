//! A scoped snapshot shared by MCP discovery and help. Native domains are
//! available independently of the SDK. SDK actions require a live handler.
use super::{
    action_safety, build_domain_tool, rust_action_schema, sdk_action, ActionSafety,
    FALLBACK_DOMAINS,
};
use crate::agents::run_control::{
    local_tools::sdk_for_run,
    tool_policy::{sdk_offered, RunFacts},
};
use crate::engines::{agent_memory, mcp::tool_error, space_claims};
use serde_json::{json, Value};

fn native(domain: &str, action: &str) -> bool {
    match domain {
        "files" | "apps" | "integrations" | "worktree" | "device" | "forge" => true,
        "orchestration" => super::orchestration_schema(action).is_some(),
        "agents" => matches!(
            action,
            "delegate" | "delegate_task" | "task_status" | "task_stop" | "wait" | "message_send" | "inbox_read"
        ),
        "memory" => !action.starts_with("channel_"),
        _ => false,
    }
}

fn actions(tool: &Value) -> impl Iterator<Item = &str> {
    tool["inputSchema"]["properties"]["action"]["enum"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|action| !action.is_empty() && action.trim() == *action)
}

pub(crate) struct Catalog {
    pub(crate) tools: Vec<Value>,
    pub(crate) sdk: Vec<Value>,
    planning: bool,
}

impl Catalog {
    pub(crate) async fn for_run(app: &tauri::AppHandle, run_id: &str) -> Self {
        let facts = crate::agents::run_control::tool_gate::facts_of_run(app, run_id).await;
        let live = sdk_for_run(app, run_id)
            .await
            .map(|s| s.tools)
            .unwrap_or_default();
        Self::build(&facts, live, |domain, action| match domain {
            "files" => crate::files::agent_paths::tools::offered(app, &format!("files_{action}")),
            "memory" if action == "space_claims" => {
                space_claims::internal_name(run_id, space_claims::SPACE_CLAIMS).is_some()
            }
            "memory" if action != "recall" => agent_memory::domain_wire(action)
                .and_then(|wire| agent_memory::internal_name(run_id, wire))
                .is_some(),
            _ => true,
        })
    }

    fn build(facts: &RunFacts, live: Vec<Value>, enabled: impl Fn(&str, &str) -> bool) -> Self {
        let planning = facts.planning;
        let mut tools = Vec::new();
        let mut sdk = Vec::new();
        let mut names = Vec::new();
        for meta in FALLBACK_DOMAINS {
            let domain = meta.name;
            // Never let an SDK tool contribute actions or fields to the private worker ledger.
            let live_tool = live.iter().find(|tool| domain != "orchestration" && tool["name"] == domain);
            let live_actions: Vec<&str> = live_tool
                .into_iter()
                .flat_map(actions)
                .filter(|action| sdk_offered(facts, domain, action))
                .filter(|action| !planning || action_safety(domain, action) == ActionSafety::Read)
                .collect();
            // Compose native actions with the SDK's current action enum. Never
            // borrow an SDK-only action from the static reference list.
            let mut available: Vec<String> = meta
                .actions
                .iter()
                .copied()
                .filter(|action| native(domain, action) && enabled(domain, action))
                .filter(|action| {
                    domain != "orchestration"
                        || crate::agents::run_control::tool_policy::orchestration_offered(facts, action)
                })
                .map(str::to_owned)
                .collect();
            for action in &live_actions {
                if (domain == "memory" && !action.starts_with("channel_"))
                    || native(domain, action)
                    || available.iter().any(|a| a == action)
                {
                    continue;
                }
                available.push((*action).to_owned());
            }
            let live_tool = live_tool.filter(|_| !live_actions.is_empty());
            let sdk_description = live_tool
                .and_then(|tool| tool["description"].as_str())
                .and_then(|text| text.split(" Actions:").next())
                .filter(|text| !text.trim().is_empty())
                .unwrap_or(meta.description);
            if let Some(live_tool) = live_tool {
                // Keep explicit channel actions and old SDK aliases available
                // through the app gateway. Its input uses the SDK contract.
                if let Some(tool) = build_domain_tool(
                    domain,
                    sdk_description,
                    &live_actions
                        .iter()
                        .map(|a| (*a).to_owned())
                        .collect::<Vec<_>>(),
                    planning,
                    Some(live_tool),
                ) {
                    sdk.push(tool);
                }
            }
            let description = if matches!(domain, "agents" | "memory") {
                meta.description
            } else {
                sdk_description
            };
            if let Some(tool) =
                build_domain_tool(domain, description, &available, planning, live_tool)
            {
                names.push(domain);
                tools.push(tool);
            }
        }
        let help = json!({
            "name": "help",
            "description": "Inspect available Misty domains, their actions, safety tiers, and exact input schemas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "domain": {"type":"string", "enum":names, "description":"Domain name to inspect."},
                    "action": {"type":"string","description":"Action to inspect in detail."}
                },
                "additionalProperties":false
            },
            "annotations":{"readOnlyHint":true}
        });
        if live.iter().any(|tool| tool["name"] == "help") && sdk_offered(facts, "help", "") {
            let mut sdk_help = help.clone();
            sdk_help["inputSchema"]["properties"]["domain"]["enum"] =
                Value::Array(sdk.iter().map(|tool| tool["name"].clone()).collect());
            sdk.insert(0, sdk_help);
        }
        tools.insert(0, help);
        Self {
            tools,
            sdk,
            planning,
        }
    }

    pub(crate) fn help(&self, arguments: &Value) -> Option<Value> {
        self.describe(arguments, &self.tools, true)
    }

    /// The app gateway exposes only SDK actions, including the SDK's older
    /// channel-file aliases. Never resolve those against native run memory.
    pub(crate) fn sdk_help(&self, arguments: &Value) -> Option<Value> {
        self.describe(arguments, &self.sdk, false)
    }

    fn describe(&self, arguments: &Value, tools: &[Value], include_native: bool) -> Option<Value> {
        let domain = arguments["domain"].as_str().unwrap_or("").trim();
        let action = sdk_action(arguments);
        let describe = |tool: &Value| {
            tool["description"]
                .as_str()
                .unwrap_or("")
                .split(" Actions:")
                .next()
                .unwrap_or("")
                .to_owned()
        };
        let answer = |body: Value| {
            Some(json!({
                "content":[{"type":"text","text":serde_json::to_string_pretty(&body).unwrap_or_default()}]
            }))
        };
        if domain.is_empty() {
            let domains = tools.iter().filter(|tool| tool["name"] != "help").map(|tool| {
                json!({"name":tool["name"], "description":describe(tool), "actions":actions(tool).collect::<Vec<_>>()})
            }).collect::<Vec<_>>();
            return answer(json!({"domains":domains}));
        }
        let Some(tool) = tools
            .iter()
            .find(|tool| tool["name"] != "help" && tool["name"] == domain)
        else {
            return Some(tool_error(format!("The {domain} domain is unavailable in this run. Call help() to list available tools.")));
        };
        if action.is_empty() {
            let list = actions(tool).map(|name| {
                let safety = action_safety(domain, name);
                json!({"name":name,"readOnly":safety == ActionSafety::Read,"safety":format!("{safety:?}").to_lowercase()})
            }).collect::<Vec<_>>();
            return answer(json!({"domain":domain,"description":describe(tool),"actions":list}));
        }
        if self.planning && action_safety(domain, action) != ActionSafety::Read {
            return Some(tool_error("Plan mode shows read-only actions.".into()));
        }
        if !actions(tool).any(|offered| offered == action) {
            return Some(tool_error(format!(
                "{domain}.{action} is unavailable in this run."
            )));
        }
        if !include_native || !native(domain, action) {
            // Only exact, permitted actions can request an SDK schema.
            if self.sdk.iter().any(|tool| tool["name"] == "help") {
                return None;
            }
            return Some(tool_error(
                "The SDK schema is unavailable in this window.".into(),
            ));
        }
        let Some(schema) = rust_action_schema(domain, action) else {
            return Some(tool_error(format!(
                "No native schema for {domain}.{action}."
            )));
        };
        let safety = action_safety(domain, action);
        answer(json!({
            "domain":domain,"action":action,"readOnly": safety==ActionSafety::Read,
            "safety":format!("{safety:?}").to_lowercase(),
            "description":schema["description"],"inputSchema":schema["inputSchema"]
        }))
    }

    #[cfg(test)]
    pub(crate) fn fixture(planning: bool) -> Self {
        let mut live: Vec<_> = FALLBACK_DOMAINS.iter().map(|meta| {
            json!({"name":meta.name,"inputSchema":{"properties":{"action":{"enum":meta.actions}}}})
        }).collect();
        live.push(json!({"name":"help"}));
        Self::build(
            &RunFacts {
                planning,
                ..RunFacts::default()
            },
            live,
            |_, _| true,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sdk(name: &str, actions: &[&str]) -> Value {
        json!({"name":name, "inputSchema":{"properties":{"action":{"enum":actions,"type":"string"}}}})
    }
    fn body(content: Option<Value>) -> Value {
        serde_json::from_str(content.unwrap()["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn orchestration_exposes_local_actions_only_and_filters_each_role() {
        let listed = |facts: RunFacts| {
            let c = Catalog::build(&facts, vec![sdk("orchestration", &["untrusted"])], |_, _| true);
            let tool = c.tools.iter().find(|tool| tool["name"] == "orchestration").unwrap();
            assert!(!c.sdk.iter().any(|tool| tool["name"] == "orchestration"));
            for (prop, schema) in tool["inputSchema"]["properties"].as_object().unwrap() {
                assert!(
                    schema.get("type").and_then(Value::as_str).is_some()
                        || schema.get("anyOf").and_then(Value::as_array).is_some()
                        || schema.get("oneOf").and_then(Value::as_array).is_some(),
                    "invalid JSON schema for orchestration property {prop}: {schema}"
                );
            }
            let actions = actions(tool).map(str::to_owned).collect::<Vec<_>>();
            for name in &actions {
                let response = body(c.help(&json!({"domain":"orchestration","action":name})));
                assert_eq!(response["inputSchema"]["properties"]["action"]["const"], name.as_str());
            }
            actions
        };
        let all = listed(RunFacts::default());
        let rows: Vec<Value> = serde_json::from_str(include_str!("orchestration.json")).unwrap();
        assert_eq!(all.len(), rows.len());
        assert!(!all.iter().any(|name| name == "untrusted"));
        let plan = listed(RunFacts { planning: true, ..RunFacts::default() });
        let worker = listed(RunFacts { parent_run_id: "parent".into(), ..RunFacts::default() });
        for row in rows {
            let name = row["action"].as_str().unwrap().to_owned();
            assert_eq!(plan.contains(&name), row["read"] == true, "{name}");
            assert_eq!(worker.contains(&name), row["worker"] == true, "{name}");
        }
    }

    #[test]
    fn closed_sdk_preserves_native_tools_without_claiming_unimplemented_capabilities() {
        let catalog = Catalog::build(&RunFacts::default(), vec![], |_, _| true);
        let overview = body(catalog.help(&json!({})));
        let listed = overview["domains"].as_array().unwrap();
        let names = listed
            .iter()
            .map(|d| d["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            catalog.tools[0]["inputSchema"]["properties"]["domain"]["enum"],
            json!(names)
        );
        for name in [
            "files",
            "memory",
            "agents",
            "device",
            "worktree",
            "forge",
            "apps",
            "integrations",
        ] {
            assert!(names.contains(&name), "{name}");
        }
        for name in ["docs", "library", "spaces", "theme", "preview", "app"] {
            assert!(!names.contains(&name), "{name}");
            assert_eq!(
                catalog.help(&json!({"domain":name})).unwrap()["isError"],
                true
            );
        }
        assert_eq!(
            catalog
                .help(&json!({"domain":"memory","action":"channel_read"}))
                .unwrap()["isError"],
            true
        );
        assert!(
            body(catalog.help(&json!({"domain":"memory","action":"read"})))["inputSchema"]
                .is_object()
        );
        assert!(
            body(catalog.help(&json!({"domain":"worktree","action":"status"})))["inputSchema"]
                .is_object()
        );
    }

    #[test]
    fn direct_sdk_help_stays_inside_the_same_filtered_sdk_list() {
        let catalog = Catalog::build(
            &RunFacts {
                planning: true,
                ..Default::default()
            },
            vec![
                json!({"name":"help"}),
                sdk(
                    "memory",
                    &["read", "write", "channel_read", "channel_write"],
                ),
                sdk("docs", &["read", "insert"]),
            ],
            |_, _| true,
        );
        let listed = body(catalog.sdk_help(&json!({})));
        let names = listed["domains"]
            .as_array()
            .unwrap()
            .iter()
            .map(|domain| domain["name"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            catalog.sdk[0]["inputSchema"]["properties"]["domain"]["enum"],
            json!(names)
        );
        assert_eq!(names.len(), 2);
        assert!(catalog
            .sdk_help(&json!({"domain":"memory","action":"read"}))
            .is_none());
        assert!(catalog
            .help(&json!({"domain":"memory","action":"read"}))
            .is_some());
        for args in [
            json!({"domain":"worktree"}),
            json!({"domain":"docs","action":"insert"}),
            json!({"domain":"memory","action":"write"}),
        ] {
            assert_eq!(catalog.sdk_help(&args).unwrap()["isError"], true);
        }
    }

    #[test]
    fn listing_and_help_obey_the_same_live_actions_and_hub_skills() {
        let mut facts = RunFacts {
            planning: true,
            hub_skills: Some(vec![]),
            ..Default::default()
        };
        let registered = vec![
            json!({"name":"help"}),
            sdk("docs", &["read", "insert"]),
            sdk("agents", &["run_status", "list"]),
            sdk("spaces", &["messages_read", "message_send"]),
            sdk(
                "memory",
                &["list", "write", "channel_list", "channel_write"],
            ),
            sdk("preview", &["logs", "open"]),
            sdk("theme", &[]),
        ];
        let catalog = Catalog::build(&facts, registered.clone(), |domain, action| {
            domain != "files" || action == "read"
        });
        let available = |name| {
            actions(
                catalog
                    .tools
                    .iter()
                    .find(|tool| tool["name"] == name)
                    .unwrap(),
            )
            .collect::<Vec<_>>()
        };
        assert_eq!(available("spaces"), ["messages_read"]);
        assert_eq!(available("files"), ["read"]);
        assert_eq!(available("preview"), ["logs"]);
        assert!(!available("agents").contains(&"run_status"));
        assert!(available("agents").contains(&"wait"));
        assert!(available("memory").contains(&"channel_list"));
        assert!(!available("memory").contains(&"channel_write"));
        assert!(!catalog
            .tools
            .iter()
            .any(|tool| tool["name"] == "docs" || tool["name"] == "theme"));
        for (domain, action) in [
            ("docs", "read"),
            ("agents", "run_status"),
            ("spaces", "info"),
            ("spaces", "message_send"),
            ("files", "stat"),
        ] {
            assert_eq!(
                catalog
                    .help(&json!({"domain":domain,"action":action}))
                    .unwrap()["isError"],
                true
            );
        }
        assert!(catalog
            .help(&json!({"domain":"spaces","action":"messages_read"}))
            .is_none());
        assert!(catalog
            .help(&json!({"domain":"preview","action":"logs"}))
            .is_none());
        facts.hub_skills = Some(vec!["docs".into(), "channels".into()]);
        facts.allowed_tools = vec!["app.misty.docs".into(), "app.misty.help".into()];
        let limited = Catalog::build(&facts, registered, |_, _| true);
        assert!(limited
            .help(&json!({"domain":"docs","action":"read"}))
            .is_none());
        assert!(!limited.tools.iter().any(|tool| tool["name"] == "spaces"));
    }
}
