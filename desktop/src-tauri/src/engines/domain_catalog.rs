//! A scoped snapshot shared by MCP discovery and help. Native domains are
//! available without a window. The rest need the window that serves them.
use super::{
    action_of, action_safety, build_domain_tool, rust_action_schema, ActionSafety, FALLBACK_DOMAINS,
};
use crate::agents::run_control::{local_tools::space_tools_of_run, tool_policy::RunFacts};
use crate::engines::mcp::tool_error;
use serde_json::{json, Value};

fn native(domain: &str, action: &str) -> bool {
    match domain {
        "files" | "worktree" | "device" | "forge" => true,
        "orchestration" => super::orchestration_schema(action).is_some(),
        "agents" => matches!(
            action,
            "delegate" | "delegate_task" | "task_status" | "task_stop" | "wait"
        ),
        "memory" => action == "recall",
        _ => false,
    }
}

fn permanently_disallowed(domain: &str, action: &str) -> bool {
    misty_tools::lookup(domain, action)
        .is_some_and(|spec| spec.fixed_limit == misty_tools::FixedLimit::Never)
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
    pub(crate) window: Vec<Value>,
    planning: bool,
}

impl Catalog {
    pub(crate) async fn for_run(app: &tauri::AppHandle, run_id: &str) -> Self {
        let facts = crate::agents::run_control::tool_gate::facts_of_run(app, run_id).await;
        let live = space_tools_of_run(app, run_id)
            .await
            .map(|s| s.tools)
            .unwrap_or_default();
        Self::build(&facts, live, |domain, action| match domain {
            "files" => crate::files::agent_paths::tools::offered(app, &format!("files_{action}")),
            _ => true,
        })
    }

    fn build(facts: &RunFacts, live: Vec<Value>, enabled: impl Fn(&str, &str) -> bool) -> Self {
        let planning = facts.planning;
        let mut tools = Vec::new();
        let mut window = Vec::new();
        let mut names = Vec::new();
        for meta in FALLBACK_DOMAINS {
            let domain = meta.name;
            // Never let a window's tool contribute actions or fields to the private worker ledger.
            let live_tool = live
                .iter()
                .find(|tool| domain != "orchestration" && tool["name"] == domain);
            let live_actions: Vec<&str> = live_tool
                .into_iter()
                .flat_map(actions)
                .filter(|action| !permanently_disallowed(domain, action))
                .filter(|action| !planning || action_safety(domain, action) == ActionSafety::Read)
                .collect();
            // Compose native actions with the window's current action enum. Never
            // borrow a window-only action from the static reference list.
            let mut available: Vec<String> = meta
                .actions
                .iter()
                .copied()
                .filter(|action| {
                    !permanently_disallowed(domain, action)
                        && native(domain, action)
                        && enabled(domain, action)
                })
                .filter(|action| {
                    domain != "orchestration"
                        || crate::agents::run_control::tool_policy::orchestration_offered(
                            facts, action,
                        )
                })
                .filter(|action| {
                    !(facts.is_bot
                        && misty_tools::lookup(domain, action).is_some_and(|spec| {
                            spec.fixed_limit == misty_tools::FixedLimit::NeverForBots
                        }))
                })
                .map(str::to_owned)
                .collect();
            for action in &live_actions {
                if native(domain, action) || available.iter().any(|a| a == action) {
                    continue;
                }
                available.push((*action).to_owned());
            }
            let live_tool = live_tool.filter(|_| !live_actions.is_empty());
            let live_description = live_tool
                .and_then(|tool| tool["description"].as_str())
                .and_then(|text| text.split(" Actions:").next())
                .filter(|text| !text.trim().is_empty())
                .unwrap_or(meta.description);
            if let Some(live_tool) = live_tool {
                if let Some(tool) = build_domain_tool(
                    domain,
                    live_description,
                    &live_actions
                        .iter()
                        .map(|a| (*a).to_owned())
                        .collect::<Vec<_>>(),
                    planning,
                    Some(live_tool),
                ) {
                    window.push(tool);
                }
            }
            let description = if matches!(domain, "agents" | "memory") {
                meta.description
            } else {
                live_description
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
        if live.iter().any(|tool| tool["name"] == "help") {
            let mut window_help = help.clone();
            window_help["inputSchema"]["properties"]["domain"]["enum"] =
                Value::Array(window.iter().map(|tool| tool["name"].clone()).collect());
            window.insert(0, window_help);
        }
        tools.insert(0, help);
        Self {
            tools,
            window,
            planning,
        }
    }

    pub(crate) fn help(&self, arguments: &Value) -> Option<Value> {
        self.describe(arguments, &self.tools, true)
    }

    /// Help for the actions the window serves.
    pub(crate) fn window_help(&self, arguments: &Value) -> Option<Value> {
        self.describe(arguments, &self.window, false)
    }

    fn describe(&self, arguments: &Value, tools: &[Value], include_native: bool) -> Option<Value> {
        let domain = arguments["domain"].as_str().unwrap_or("").trim();
        let action = action_of(arguments);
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
                "content":[{"type":"text","text":serde_json::to_string(&body).unwrap_or_default()}]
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
            // Only exact, permitted actions can request a schema from the window.
            if self.window.iter().any(|tool| tool["name"] == "help") {
                return None;
            }
            return Some(tool_error(
                "This action's schema is unavailable in this window.".into(),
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

    fn live(name: &str, actions: &[&str]) -> Value {
        json!({"name":name, "inputSchema":{"properties":{"action":{"enum":actions,"type":"string"}}}})
    }
    fn body(content: Option<Value>) -> Value {
        serde_json::from_str(content.unwrap()["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn orchestration_exposes_local_actions_only_and_filters_each_role() {
        let listed = |facts: RunFacts| {
            let c = Catalog::build(
                &facts,
                vec![live("orchestration", &["untrusted"])],
                |_, _| true,
            );
            let tool = c
                .tools
                .iter()
                .find(|tool| tool["name"] == "orchestration")
                .unwrap();
            assert!(!c.window.iter().any(|tool| tool["name"] == "orchestration"));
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
                assert_eq!(
                    response["inputSchema"]["properties"]["action"]["const"],
                    name.as_str()
                );
            }
            actions
        };
        let all = listed(RunFacts::default());
        let rows: Vec<Value> = serde_json::from_str(include_str!("orchestration.json")).unwrap();
        assert_eq!(all.len(), rows.len());
        assert!(!all.iter().any(|name| name == "untrusted"));
        let plan = listed(RunFacts {
            planning: true,
            ..RunFacts::default()
        });
        let worker = listed(RunFacts {
            parent_run_id: "parent".into(),
            ..RunFacts::default()
        });
        for row in rows {
            let name = row["action"].as_str().unwrap().to_owned();
            assert_eq!(plan.contains(&name), row["read"] == true, "{name}");
            assert_eq!(worker.contains(&name), row["worker"] == true, "{name}");
        }
    }

    #[test]
    fn a_closed_window_preserves_native_tools_without_claiming_unimplemented_capabilities() {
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
        for name in ["files", "memory", "agents", "device", "worktree", "forge"] {
            assert!(names.contains(&name), "{name}");
        }
        assert!(!names.contains(&"integrations"));
        for name in ["docs", "library", "spaces", "theme", "preview", "app"] {
            assert!(!names.contains(&name), "{name}");
            assert_eq!(
                catalog.help(&json!({"domain":name})).unwrap()["isError"],
                true
            );
        }
        assert_eq!(
            catalog
                .help(&json!({"domain":"memory","action":"read"}))
                .unwrap()["isError"],
            true
        );
        assert!(
            body(catalog.help(&json!({"domain":"memory","action":"recall"})))["inputSchema"]
                .is_object()
        );
        assert!(
            body(catalog.help(&json!({"domain":"worktree","action":"status"})))["inputSchema"]
                .is_object()
        );
    }

    #[test]
    fn window_help_stays_inside_the_same_filtered_list() {
        let catalog = Catalog::build(
            &RunFacts {
                planning: true,
                ..Default::default()
            },
            vec![
                json!({"name":"help"}),
                live("memory", &["read", "save"]),
                live("docs", &["read", "insert"]),
            ],
            |_, _| true,
        );
        let listed = body(catalog.window_help(&json!({})));
        let names = listed["domains"]
            .as_array()
            .unwrap()
            .iter()
            .map(|domain| domain["name"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            catalog.window[0]["inputSchema"]["properties"]["domain"]["enum"],
            json!(names)
        );
        assert_eq!(names.len(), 2);
        assert!(catalog
            .window_help(&json!({"domain":"memory","action":"read"}))
            .is_none());
        assert!(catalog
            .help(&json!({"domain":"memory","action":"recall"}))
            .is_some());
        for args in [
            json!({"domain":"worktree"}),
            json!({"domain":"docs","action":"insert"}),
            json!({"domain":"memory","action":"save"}),
        ] {
            assert_eq!(catalog.window_help(&args).unwrap()["isError"], true);
        }
    }

    #[test]
    fn listing_and_help_obey_the_same_live_actions() {
        let facts = RunFacts {
            planning: true,
            ..Default::default()
        };
        let registered = vec![
            json!({"name":"help"}),
            live("docs", &["read", "insert"]),
            live("agents", &["run_status", "list"]),
            live("spaces", &["messages_read", "message_send"]),
            live("memory", &["list", "save"]),
            live("preview", &["list", "open"]),
            live("theme", &[]),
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
        assert_eq!(available("preview"), ["list"]);
        assert!(!available("agents").contains(&"run_status"));
        assert!(available("agents").contains(&"wait"));
        assert_eq!(available("memory"), ["recall", "list"]);
        assert!(!catalog.tools.iter().any(|tool| tool["name"] == "theme"));
        for (domain, action) in [
            ("docs", "insert"),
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
            .help(&json!({"domain":"preview","action":"list"}))
            .is_none());
    }
}
