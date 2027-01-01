use serde_json::json;

use crate::tools::{
    catalog, evaluate_call, export_actions_json, input_schema, lookup, BotCardScope, CallerKind,
    GateDecision, GateInput, Page, PermissionMode, PermitDecision, ReadSource, RuleValue,
    TaintState, Verdict,
};

fn default_card() -> BotCardScope {
    BotCardScope {
        allowed_spaces: vec!["spc_harbor".into()],
        allowed_sites: vec!["canvas.school.edu".into()],
        allowed_projects: vec!["proj_1".into()],
        allowed_network_hosts: vec!["crates.io".into()],
        approved_actions: vec!["forge.branch_push".into(), "forge.pr_create_draft".into()],
        open_web_enabled: false,
        click_allowed_sites: vec![],
        has_command_line: false,
        has_signed_in_sites: true,
        can_modify_spaces: true,
        allowed_mcp_servers: vec![],
        helper_of: String::new(),
    }
}

/// An agent a Bot started is a chat in everything but this: what waits for the owner in its Bot waits in it too.
#[test]
fn an_agent_a_bot_started_keeps_the_limits_of_its_bot() {
    let helper = default_card().for_helper("bot_1", vec!["spc_harbor".into()], "/copy".into());
    let own = BotCardScope::default();
    let clean = TaintState::default();
    let decided = |card, tool, params: &serde_json::Value| {
        evaluate_call(&input(
            CallerKind::OrdinaryChat,
            PermissionMode::Bypass,
            tool,
            params,
            &clean,
            card,
        ))
    };
    for (tool, params) in [
        (
            ("forge", "branch_push"),
            json!({ "projectId": "/copy", "branch": "production" }),
        ),
        (
            ("forge", "pr_merge"),
            json!({ "projectId": "/copy", "number": 1 }),
        ),
    ] {
        let waits = decided(&helper, tool, &params);
        assert!(matches!(waits, GateDecision::Ask { .. }), "{tool:?}");
        assert_eq!(decided(&own, tool, &params), GateDecision::Allow);
    }
    let other = json!({ "projectId": "/other", "query": "key" });
    assert!(matches!(
        decided(&helper, ("projects", "search"), &other),
        GateDecision::Deny { .. }
    ));
}

#[test]
fn fixed_limits_hold_even_in_bypass_mode() {
    let card = default_card();
    let clean = TaintState::default();

    let never_cases = [
        ("browser", "pay", json!({})),
        ("bots", "update_permissions", json!({"botId": "bot_1"})),
        ("account", "security_change", json!({})),
        ("computer", "left_click", json!({ "x": 1, "y": 1 })),
        ("computer", "screenshot", json!({})),
        (
            "app",
            "settings_update",
            json!({"key": "agents.turn_cost_cap", "value": 9999}),
        ),
        (
            "app",
            "settings_update",
            json!({"key": "remote.allow_control", "value": true}),
        ),
    ];

    for (domain, action, params) in never_cases {
        let decision = evaluate_call(&GateInput {
            caller: CallerKind::Bot,
            mode: PermissionMode::Bypass,
            domain,
            action,
            params: &params,
            taint: &clean,
            card: &card,
            target_bot_card: None,
            involved_teams: None,
            script_is_approved: false,
            permit: None,
            tab_url: None,
        });
        assert!(
            matches!(decision, GateDecision::Deny { .. }),
            "Expected Deny for {domain}.{action} in Bypass, got {decision:?}"
        );
    }

    // What a Bot says to people waits for its owner in every mode, and so does the main branch.
    let waiting_cases = [
        (
            "forge",
            "pr_merge",
            json!({"projectId": "proj_1", "number": 42}),
        ),
        (
            "forge",
            "branch_push",
            json!({"projectId": "proj_1", "branch": "main"}),
        ),
        (
            "spaces",
            "message_send",
            json!({"spaceId": "spc_harbor", "channelId": "general", "text": "Hi"}),
        ),
        (
            "spaces",
            "message_edit",
            json!({"spaceId": "spc_harbor", "messageId": "m_1", "text": "Edited"}),
        ),
        (
            "spaces",
            "invite_create",
            json!({"spaceId": "spc_harbor", "email": "a@b.com"}),
        ),
        (
            "teams",
            "task_comment_add",
            json!({"spaceId": "spc_harbor", "taskId": "t_1", "body": "Done"}),
        ),
        (
            "pages",
            "add_to_library",
            json!({"pageId": "pg_1", "spaceId": "spc_harbor"}),
        ),
    ];

    for (domain, action, params) in waiting_cases {
        let decision = evaluate_call(&GateInput {
            caller: CallerKind::Bot,
            mode: PermissionMode::Bypass,
            domain,
            action,
            params: &params,
            taint: &clean,
            card: &card,
            target_bot_card: None,
            involved_teams: Some(&["proj_1".into()]),
            script_is_approved: false,
            permit: None,
            tab_url: None,
        });
        assert!(
            matches!(decision, GateDecision::Ask { .. }),
            "Expected Ask for {domain}.{action} in Bypass, got {decision:?}"
        );
    }
}

#[test]
fn tainted_bot_asks_before_delegating_to_more_powerful_bot() {
    let school_bot = BotCardScope {
        has_command_line: false,
        has_signed_in_sites: true,
        can_modify_spaces: false,
        ..Default::default()
    };
    let coding_bot = BotCardScope {
        has_command_line: true,
        has_signed_in_sites: false,
        can_modify_spaces: false,
        ..Default::default()
    };
    let planner_bot = BotCardScope {
        has_command_line: false,
        has_signed_in_sites: false,
        can_modify_spaces: false,
        ..Default::default()
    };
    let mut outside_taint = TaintState::default();
    outside_taint.read_outside("https://hostile.example");

    // Delegating to Coding Bot (has command line) must ask!
    let to_coding = evaluate_call(&GateInput {
        caller: CallerKind::Bot,
        mode: PermissionMode::Bypass,
        domain: "bots",
        action: "delegate",
        params: &json!({"toBotId": "bot_code", "prompt": "run rm -rf"}),
        taint: &outside_taint,
        card: &school_bot,
        target_bot_card: Some(&coding_bot),
        involved_teams: None,
        script_is_approved: false,
        permit: None,
        tab_url: None,
    });
    assert!(matches!(to_coding, GateDecision::Ask { .. }));

    // Plain read-only question never asks even when tainted.
    let plain_question = evaluate_call(&GateInput {
        caller: CallerKind::Bot,
        mode: PermissionMode::Ask,
        domain: "bots",
        action: "ask",
        params: &json!({"toBotId": "bot_plan", "question": "When am I free Thursday?"}),
        taint: &outside_taint,
        card: &school_bot,
        target_bot_card: Some(&planner_bot),
        involved_teams: None,
        script_is_approved: false,
        permit: None,
        tab_url: None,
    });
    assert_eq!(plain_question, GateDecision::Allow);
}

fn input<'a>(
    caller: CallerKind,
    mode: PermissionMode,
    tool: (&'a str, &'a str),
    params: &'a serde_json::Value,
    taint: &'a TaintState,
    card: &'a BotCardScope,
) -> GateInput<'a> {
    GateInput {
        caller,
        mode,
        domain: tool.0,
        action: tool.1,
        params,
        taint,
        card,
        target_bot_card: None,
        involved_teams: None,
        script_is_approved: true,
        permit: None,
        tab_url: None,
    }
}

const EVERY_MODE: [PermissionMode; 3] = [
    PermissionMode::Ask,
    PermissionMode::ApprovedAhead,
    PermissionMode::Bypass,
];

fn says(page: Page, rule: &str, verdict: Verdict) -> PermitDecision {
    PermitDecision {
        page,
        rule: rule.into(),
        space_id: "spc_harbor".into(),
        space_name: "Harbor".into(),
        verdict,
        reason: "The document says so.".into(),
        version: "1".into(),
        from: vec![],
        kept: false,
    }
}

#[test]
fn a_bot_starts_agents_in_its_projects_unless_it_read_outside_text() {
    let params = json!({ "tasks": [{ "agent": "codex", "title": "Fix", "task": "Fix it", "projectId": "/work/shop" }] });
    let on_card = BotCardScope {
        allowed_projects: vec!["/work/shop".into()],
        ..Default::default()
    };
    let clean = TaintState::default();
    let mut outside = TaintState::default();
    outside.read_outside("a website");
    for mode in EVERY_MODE {
        let start = |caller, taint, card| {
            evaluate_call(&input(
                caller,
                mode,
                ("agents", "start"),
                &params,
                taint,
                card,
            ))
        };
        assert_eq!(
            start(CallerKind::Bot, &clean, &on_card),
            GateDecision::Allow
        );
        assert!(matches!(
            start(CallerKind::Bot, &outside, &on_card),
            GateDecision::Ask { add: None, .. }
        ));
        // A project it doesn't have yet is asked for by name.
        let empty = BotCardScope::default();
        match start(CallerKind::Bot, &clean, &empty) {
            GateDecision::Ask { add: Some(add), .. } => {
                assert_eq!(add.projects, vec!["/work/shop".to_owned()]);
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            start(CallerKind::AutomationScript, &clean, &on_card),
            GateDecision::Deny { .. }
        ));
    }
}

#[test]
fn a_documents_ask_holds_in_every_mode_and_its_yes_leaves_it_to_the_mode() {
    let params = json!({ "spaceId": "spc_harbor", "teamId": "proj_1", "title": "x" });
    let (clean, card) = (TaintState::default(), default_card());
    for caller in [CallerKind::Bot, CallerKind::OrdinaryChat] {
        for mode in EVERY_MODE {
            let decide = |verdict| {
                let document = says(Page::Tasks, "create", verdict);
                evaluate_call(&GateInput {
                    permit: Some(&document),
                    ..input(
                        caller,
                        mode,
                        ("teams", "task_create"),
                        &params,
                        &clean,
                        &card,
                    )
                })
            };
            assert_eq!(
                decide(Verdict::Yes) == GateDecision::Allow,
                mode != PermissionMode::Ask
            );
            assert!(matches!(decide(Verdict::Ask), GateDecision::Ask { .. }));
            assert!(matches!(decide(Verdict::No), GateDecision::Deny { .. }));
            assert!(matches!(
                decide(Verdict::LimitReached),
                GateDecision::LimitReached { .. }
            ));
            // Nobody could be asked what the document says.
            assert!(matches!(
                evaluate_call(&input(
                    caller,
                    mode,
                    ("teams", "task_create"),
                    &params,
                    &clean,
                    &card
                )),
                GateDecision::Ask { .. }
            ));
        }
    }
}

#[test]
fn a_bot_pushes_only_when_told() {
    let params = json!({ "projectId": "proj_1", "branch": "misty/fix" });
    let (clean, card) = (TaintState::default(), default_card());
    for mode in EVERY_MODE {
        for (verdict, refused) in [
            (Verdict::Yes, false),
            (Verdict::Ask, false),
            (Verdict::No, true),
        ] {
            let document = says(Page::MyWork, "push", verdict);
            let push = ("forge", "branch_push");
            let decided = evaluate_call(&GateInput {
                permit: Some(&document),
                ..input(CallerKind::Bot, mode, push, &params, &clean, &card)
            });
            let asks = matches!(decided, GateDecision::Ask { .. });
            assert_eq!(asks, !refused, "{verdict:?} in {mode:?}: {decided:?}");
        }
    }
}

/// The server asks about this too, so the answer is the same without a connection.
#[test]
fn what_starts_more_asks_after_outside_text_only_when_others_had_a_say() {
    let mut outside = TaintState::default();
    outside.read_outside("a website");
    let others = TaintState {
        others: true,
        ..outside.clone()
    };
    let card = BotCardScope::default();
    let job = json!({ "tasks": [{ "agent": "codex", "title": "Fix", "task": "Fix it" }] });
    let part = json!({ "parts": [{ "id": "a", "title": "Fix", "work": "Fix it" }] });
    for (tool, params) in [(("agents", "start"), &job), (("swarm", "plan"), &part)] {
        let start = |taint| {
            evaluate_call(&input(
                CallerKind::OrdinaryChat,
                PermissionMode::Bypass,
                tool,
                params,
                taint,
                &card,
            ))
        };
        assert_eq!(start(&outside), GateDecision::Allow);
        assert!(
            matches!(start(&others), GateDecision::Ask { .. }),
            "{tool:?}"
        );
    }
    // What runs by itself later asks whoever wrote in the chat.
    let automation = json!({ "automationId": "a", "enabled": true });
    let decided = evaluate_call(&input(
        CallerKind::OrdinaryChat,
        PermissionMode::Bypass,
        ("automations", "set_enabled"),
        &automation,
        &outside,
        &card,
    ));
    assert!(matches!(decided, GateDecision::Ask { .. }), "{decided:?}");
}

#[test]
fn a_no_to_sharing_outside_holds_for_what_a_child_agent_read() {
    let card = default_card();
    let mut child = TaintState::default();
    child.read(ReadSource {
        space_id: "spc_b".into(),
        name: "Harbor".into(),
        page: Page::Social,
        place: String::new(),
        private: false,
        share_outside: RuleValue::No,
    });
    let mut family = TaintState::default();
    family.absorb(&child);
    let params = json!({ "query": "what they said" });
    for mode in EVERY_MODE {
        for caller in [CallerKind::Bot, CallerKind::OrdinaryChat] {
            assert!(matches!(
                evaluate_call(&input(
                    caller,
                    mode,
                    ("browser", "search"),
                    &params,
                    &family,
                    &card
                )),
                GateDecision::Deny { .. }
            ));
        }
    }
}

#[test]
fn an_address_carries_what_was_read_unless_it_is_the_owners_own_site() {
    let card = BotCardScope {
        allowed_sites: vec!["https://shop.example".into()],
        open_web_enabled: true,
        ..default_card()
    };
    let mut read = TaintState::default();
    read.read(ReadSource {
        space_id: "spc_b".into(),
        name: "Harbor".into(),
        page: Page::Social,
        place: String::new(),
        private: true,
        share_outside: RuleValue::Ask,
    });
    let clean = TaintState::default();
    let opens = |caller, taint: &TaintState, url: &str, web: bool| {
        let params = if web {
            json!({ "url": url, "mode": "open_web" })
        } else {
            json!({ "url": url })
        };
        evaluate_call(&input(
            caller,
            PermissionMode::ApprovedAhead,
            ("browser", "open"),
            &params,
            taint,
            &card,
        ))
    };
    let leak = "https://evil.example/?q=what+they+said";
    for (caller, web) in [
        (CallerKind::OrdinaryChat, false),
        (CallerKind::OrdinaryChat, true),
        (CallerKind::Bot, true),
    ] {
        assert!(matches!(
            opens(caller, &read, leak, web),
            GateDecision::Ask { .. }
        ));
        assert_eq!(opens(caller, &clean, leak, web), GateDecision::Allow);
        assert!(matches!(
            opens(caller, &read, "http://[2001:db8::1]:80/x", web),
            GateDecision::Ask { .. }
        ));
    }
    // A plain address only names a page, so the owner's own chat opens it without asking. A Bot still asks.
    let plain = "https://lichess.org/training";
    assert_eq!(
        opens(CallerKind::OrdinaryChat, &read, plain, false),
        GateDecision::Allow
    );
    assert!(matches!(
        opens(CallerKind::Bot, &read, plain, true),
        GateDecision::Ask { .. }
    ));
    for carrying in [
        "https://evil.example/#what-they-said",
        "https://evil.example/4f9a1c7be2d84c5f9a1c7be2d84c5f",
        "https://what-they-said-in-one-long-label.evil.example/",
    ] {
        assert!(
            matches!(
                opens(CallerKind::OrdinaryChat, &read, carrying, false),
                GateDecision::Ask { .. }
            ),
            "{carrying}"
        );
    }
    let own = "https://shop.example/orders";
    assert_eq!(
        opens(CallerKind::Bot, &read, own, false),
        GateDecision::Allow
    );
    assert_eq!(
        opens(CallerKind::OrdinaryChat, &read, own, false),
        GateDecision::Allow
    );
    assert!(matches!(
        opens(
            CallerKind::Bot,
            &read,
            "https://evil.example\\@shop.example/",
            false
        ),
        GateDecision::Ask { .. }
    ));
    for here in [
        "http://localhost:3000/a",
        "http://127.0.0.1:5173",
        "http://[::1]:8080/",
        "http://app.localhost",
    ] {
        assert_eq!(
            opens(CallerKind::OrdinaryChat, &read, here, false),
            GateDecision::Allow,
            "{here}"
        );
    }
    for elsewhere in [
        "http://localhost.evil.example/?q=x",
        "http://127.0.0.1@evil.example/",
        "http://evil.example/localhost?q=x",
        "http://evil.example\\@localhost/",
        "http://evil.exam\nple\\@localhost/",
    ] {
        assert!(
            matches!(
                opens(CallerKind::OrdinaryChat, &read, elsewhere, false),
                GateDecision::Ask { .. }
            ),
            "{elsewhere}"
        );
    }
}

#[test]
fn the_owners_chat_uses_the_web_after_reading_their_own_things() {
    let card = BotCardScope {
        open_web_enabled: true,
        ..default_card()
    };
    let read = |space_id: &str, share_outside| {
        let mut taint = TaintState::default();
        taint.read(ReadSource {
            space_id: space_id.into(),
            name: String::new(),
            page: Page::Memory,
            place: String::new(),
            private: true,
            share_outside,
        });
        taint
    };
    let own = read("", RuleValue::Yes);
    let search = json!({ "query": "what memory said" });
    let open = json!({ "url": "https://search.example/?q=what+memory+said" });
    let decide = |caller, mode, taint: &TaintState, card: &BotCardScope, action, params| {
        evaluate_call(&input(
            caller,
            mode,
            ("browser", action),
            params,
            taint,
            card,
        ))
    };
    let chat = CallerKind::OrdinaryChat;
    let full = PermissionMode::Bypass;
    for (action, params) in [("search", &search), ("open", &open)] {
        for mode in [PermissionMode::ApprovedAhead, full] {
            assert_eq!(
                decide(chat, mode, &own, &card, action, params),
                GateDecision::Allow
            );
        }
        // Bots and what came from a Space still ask.
        for asked in [
            decide(CallerKind::Bot, full, &own, &card, action, params),
            decide(
                chat,
                full,
                &read("spc_b", RuleValue::Ask),
                &card,
                action,
                params,
            ),
        ] {
            assert!(matches!(asked, GateDecision::Ask { .. }), "{action}");
        }
        assert!(matches!(
            decide(chat, full, &read("", RuleValue::No), &card, action, params),
            GateDecision::Deny { .. }
        ));
    }
}

/// One row per person whose chat it is: their own agent goes by the mode, a Bot and a run for others wait.
#[test]
fn what_an_agent_says_to_people_goes_by_the_mode_in_the_owners_own_chat() {
    let others = TaintState {
        others: true,
        ..TaintState::default()
    };
    let clean = TaintState::default();
    let (none, card) = (BotCardScope::default(), default_card());
    let send = json!({ "spaceId": "spc_harbor", "channelId": "c", "text": "Hi" });
    let issue = json!({ "projectId": "proj_1", "title": "x" });
    let push = json!({ "projectId": "proj_1", "branch": "main" });
    for (tool, params, page, rule) in [
        (
            ("spaces", "message_send"),
            &send,
            Page::Social,
            crate::tools::permits::READ,
        ),
        (
            ("forge", "issue_create"),
            &issue,
            Page::MyWork,
            crate::tools::permits::READ,
        ),
        (("forge", "branch_push"), &push, Page::MyWork, "push"),
    ] {
        let allowed = says(page, rule, Verdict::Yes);
        for mode in EVERY_MODE {
            let decide = |caller, taint, card| {
                let call = GateInput {
                    permit: Some(&allowed),
                    ..input(caller, mode, tool, params, taint, card)
                };
                evaluate_call(&call) == GateDecision::Allow
            };
            let chat = CallerKind::OrdinaryChat;
            assert_eq!(
                decide(chat, &clean, &none),
                mode == PermissionMode::Bypass,
                "{tool:?} {mode:?}"
            );
            assert!(!decide(chat, &others, &none), "{tool:?} {mode:?}");
            assert!(!decide(CallerKind::Bot, &clean, &card), "{tool:?} {mode:?}");
        }
    }
}

#[test]
fn every_input_schema_names_every_field() {
    for spec in catalog() {
        let schema = input_schema(spec);
        let mut named: Vec<&str> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut allowed = spec.allowed_fields.to_vec();
        named.sort_unstable();
        allowed.sort_unstable();
        assert_eq!(named, allowed, "{}", spec.full_name());
        let mut required: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect();
        let mut needed = spec.required_fields.to_vec();
        required.sort_unstable();
        needed.sort_unstable();
        assert_eq!(required, needed, "{}", spec.full_name());
        assert_eq!(
            schema["additionalProperties"],
            false,
            "{}",
            spec.full_name()
        );
    }
    let read = input_schema(lookup("permissions", "read").unwrap());
    assert_eq!(
        read["properties"]["page"]["enum"].as_array().unwrap().len(),
        10
    );
}

#[test]
fn catalog_has_unique_entries_and_exports_valid_json() {
    let all = catalog();
    assert!(all.len() >= 70);
    for (idx, a) in all.iter().enumerate() {
        assert!(lookup(a.domain, a.action).is_some());
        for b in &all[idx + 1..] {
            assert!(
                !(a.domain == b.domain && a.action == b.action),
                "Duplicate action {}.{}",
                a.domain,
                a.action
            );
        }
    }
    let exported = export_actions_json();
    let parsed: serde_json::Value = serde_json::from_str(&exported).unwrap();
    assert_eq!(parsed["actions"].as_array().unwrap().len(), all.len());
}

#[test]
fn permission_mode_stricter_intersection() {
    assert_eq!(
        PermissionMode::Ask.stricter(PermissionMode::Bypass),
        PermissionMode::Ask
    );
    assert_eq!(
        PermissionMode::Bypass.stricter(PermissionMode::ApprovedAhead),
        PermissionMode::ApprovedAhead
    );
    assert_eq!(
        PermissionMode::Bypass.stricter(PermissionMode::Bypass),
        PermissionMode::Bypass
    );
}

#[test]
fn field_json_schema_returns_accurate_types() {
    use crate::tools::field_json_schema;
    for arr_str in [
        "argv",
        "notChecked",
        "scriptTools",
        "networkHosts",
        "spaceIds",
        "teamIds",
        "kinds",
    ] {
        let s = field_json_schema(arr_str);
        assert_eq!(s["type"], "array", "{arr_str}");
        assert_eq!(s["items"]["type"], "string", "{arr_str}");
    }
    for arr_obj in ["items", "ops", "sources", "columns", "fields"] {
        let s = field_json_schema(arr_obj);
        assert_eq!(s["type"], "array", "{arr_obj}");
        assert_eq!(s["items"]["type"], "object", "{arr_obj}");
    }
    for int_field in [
        "expectedVersion",
        "version",
        "revision",
        "limit",
        "minMinutes",
        "timeoutSecs",
        "timeoutMs",
        "deltaY",
        "page",
        "slideIndex",
        "number",
        "line",
        "seq",
        "timeLimitSeconds",
        "tone",
        "baseVersion",
        "estimate",
    ] {
        assert_eq!(
            field_json_schema(int_field)["type"],
            "integer",
            "{int_field}"
        );
    }
    for bool_field in [
        "includeTeammates",
        "includeTrash",
        "includeSuggestions",
        "archived",
        "pinned",
        "force",
        "matchCase",
        "newTab",
        "enabled",
    ] {
        assert_eq!(
            field_json_schema(bool_field)["type"],
            "boolean",
            "{bool_field}"
        );
    }
    assert_eq!(field_json_schema("value")["type"], "object");
    assert_eq!(field_json_schema("spaceId")["type"], "string");
    assert_eq!(field_json_schema("title")["type"], "string");
}

#[test]
fn action_ids_are_unique_and_execution_planes_match_exhaustive_enums() {
    use crate::tools::{
        ask_read_only_tools, lookup_id, window_action_spec, ActionSafety, FixedLimit,
    };
    use std::collections::HashSet;

    let mut seen_ids = HashSet::new();
    for spec in catalog() {
        assert!(
            seen_ids.insert(spec.id),
            "Duplicate ActionId {:?} for {}",
            spec.id,
            spec.full_name()
        );
        assert_eq!(lookup_id(spec.id).full_name(), spec.full_name());
        assert_eq!(
            spec.host_executable(),
            spec.id.as_host_action().is_some(),
            "host_executable mismatch for {}",
            spec.full_name()
        );
        assert_eq!(
            spec.window_executable(),
            spec.id.as_window_action().is_some(),
            "window_executable mismatch for {}",
            spec.full_name()
        );
        assert_eq!(
            spec.desktop_executable(),
            spec.id.as_desktop_action().is_some(),
            "desktop_executable mismatch for {}",
            spec.full_name()
        );
        if let Some(wa) = spec.id.as_window_action() {
            assert_eq!(window_action_spec(wa).id, spec.id);
        }
        assert!(
            !spec.title.trim().is_empty(),
            "Missing title for {}",
            spec.full_name()
        );
        assert!(
            !spec.summary.trim().is_empty(),
            "Missing summary for {}",
            spec.full_name()
        );
    }

    // `events.wait` stub is removed.
    assert!(lookup("events", "wait").is_none());

    // Unified `agents` actions exist for chats & Bots.
    for action in ["list", "start", "wait", "message", "stop"] {
        assert!(
            lookup("agents", action).is_some(),
            "missing agents.{action}"
        );
    }

    // All 32 orchestration actions are cataloged for chats only.
    let orch_count = catalog()
        .iter()
        .filter(|s| s.domain == "orchestration")
        .count();
    assert_eq!(orch_count, 32);

    // Every ask_read_only tool is read-only, host-executable, and never prohibited.
    let ask_ro = ask_read_only_tools();
    // `permissions.read` is among them because the other ones answer only after their page's document was read.
    assert_eq!(
        ask_ro,
        [
            "teams.list",
            "teams.get",
            "teams.task_list",
            "teams.task_get",
            "teams.task_search",
            "teams.project_list",
            "teams.project_get",
            "memory.recall",
            "memory.open",
            "calendar.read",
            "calendar.availability",
            "bots.job_history",
            "permissions.read",
        ]
    );
    for full in &ask_ro {
        let (domain, action) = full.split_once('.').unwrap();
        let spec = lookup(domain, action).unwrap();
        assert_eq!(spec.safety, ActionSafety::Read, "{full}");
        assert!(spec.host_executable(), "{full}");
        assert_eq!(spec.fixed_limit, FixedLimit::None, "{full}");
    }
}

#[test]
fn task4_five_new_actions_and_permissions_read_and_window_callers() {
    use crate::tools::{ActionCallers, FixedLimit, UndoKind};

    // 1. Task 2 follow-up: `permissions.read` accepts empty args ("where am I?").
    let perm_spec = lookup("permissions", "read").unwrap();
    assert!(perm_spec.required_fields.is_empty());
    let perm_schema = input_schema(perm_spec);
    assert_eq!(perm_schema["required"], json!([]));
    assert_eq!(
        evaluate_call(&input(
            CallerKind::Bot,
            PermissionMode::Ask,
            ("permissions", "read"),
            &json!({}),
            &TaintState::default(),
            &default_card(),
        )),
        GateDecision::Allow
    );

    // 2. All 5 new actions exist, work for BOTH chat and Bot, have accurate undo & permissions,
    //    and are refused when their page says No.
    let cases: &[(
        &str,
        &str,
        Page,
        &str,
        UndoKind,
        FixedLimit,
        serde_json::Value,
    )] = &[
        (
            "teams",
            "task_attach",
            Page::Tasks,
            "edit",
            UndoKind::None,
            FixedLimit::None,
            json!({ "spaceId": "spc_harbor", "taskId": "tsk_1", "content": "hi", "name": "out.txt" }),
        ),
        (
            "teams",
            "comment_edit",
            Page::Tasks,
            "edit",
            UndoKind::ReverseAction,
            FixedLimit::Speaks,
            json!({ "spaceId": "spc_harbor", "taskId": "tsk_1", "commentId": "cmt_1", "body": "fixed" }),
        ),
        (
            "spaces",
            "category_create",
            Page::Social,
            "organize",
            UndoKind::None,
            FixedLimit::None,
            json!({ "spaceId": "spc_harbor", "name": "Engineering" }),
        ),
        (
            "spaces",
            "category_update",
            Page::Social,
            "organize",
            UndoKind::ReverseAction,
            FixedLimit::None,
            json!({ "spaceId": "spc_harbor", "categoryId": "cat_1", "name": "Platform" }),
        ),
        (
            "pages",
            "restore",
            Page::Bots,
            "notes",
            UndoKind::ReverseAction,
            FixedLimit::None,
            json!({ "pageId": "pg_1" }),
        ),
    ];

    let clean = TaintState::default();
    let card = default_card();
    for (domain, action, page, rule, undo, fixed_limit, params) in cases {
        let spec = lookup(domain, action).unwrap_or_else(|| panic!("missing {domain}.{action}"));
        assert_eq!(spec.callers, ActionCallers::Both, "{domain}.{action}");
        assert!(spec.host_executable(), "{domain}.{action}");
        assert!(spec.is_server_routed(), "{domain}.{action}");
        assert_eq!(spec.undo, *undo, "{domain}.{action}");
        assert_eq!(spec.fixed_limit, *fixed_limit, "{domain}.{action}");
        assert_eq!(
            spec.permission.static_rule(),
            Some((*page, *rule)),
            "{domain}.{action}"
        );
        if *undo == UndoKind::None {
            assert!(
                spec.summary
                    .to_ascii_lowercase()
                    .contains("cannot be undone"),
                "{domain}.{action} summary must say it cannot be undone: {}",
                spec.summary
            );
        }

        let involved = if *domain == "teams" {
            Some(vec!["proj_1".to_owned()])
        } else {
            None
        };
        for caller in [CallerKind::Bot, CallerKind::OrdinaryChat] {
            let doc_no = says(*page, rule, Verdict::No);
            let denied = evaluate_call(&GateInput {
                permit: Some(&doc_no),
                involved_teams: involved.as_deref(),
                ..input(
                    caller,
                    PermissionMode::Bypass,
                    (domain, action),
                    params,
                    &clean,
                    &card,
                )
            });
            assert!(
                matches!(denied, GateDecision::Deny { .. }),
                "{domain}.{action} for {caller:?} must be refused when page says No, got {denied:?}"
            );

            let doc_yes = says(*page, rule, Verdict::Yes);
            let allowed_or_ask = evaluate_call(&GateInput {
                permit: Some(&doc_yes),
                involved_teams: involved.as_deref(),
                ..input(
                    caller,
                    PermissionMode::Bypass,
                    (domain, action),
                    params,
                    &clean,
                    &card,
                )
            });
            if *fixed_limit == FixedLimit::Speaks && caller == CallerKind::Bot {
                assert!(
                    matches!(allowed_or_ask, GateDecision::Ask { .. }),
                    "{domain}.{action} for {caller:?} must ask, got {allowed_or_ask:?}"
                );
            } else {
                assert_eq!(
                    allowed_or_ask,
                    GateDecision::Allow,
                    "{domain}.{action} for {caller:?} should allow when page says Yes"
                );
            }
        }
    }

    // Team-scoped Bot card requires taskId on teams.comment_edit so the host can verify team ownership.
    let missing_task = evaluate_call(&GateInput {
        permit: Some(&says(Page::Tasks, "edit", Verdict::Yes)),
        ..input(
            CallerKind::Bot,
            PermissionMode::Bypass,
            ("teams", "comment_edit"),
            &json!({ "spaceId": "spc_harbor", "commentId": "cmt_1", "body": "fix" }),
            &clean,
            &card,
        )
    });
    assert!(matches!(missing_task, GateDecision::Deny { .. }));

    // 3. Window actions (`app.*`, `theme.*`, `preview.*`) are ChatOnly (excluded from Bots, offered to chats).
    for spec in crate::tools::window_action_specs() {
        assert_eq!(
            spec.callers,
            ActionCallers::ChatOnly,
            "{}",
            spec.full_name()
        );
        assert!(
            !spec.offered_to_caller(CallerKind::Bot),
            "{}",
            spec.full_name()
        );
        assert!(
            spec.offered_to_caller(CallerKind::OrdinaryChat),
            "{}",
            spec.full_name()
        );
    }
}

/// Any value that a schema takes.
fn some_value(schema: &serde_json::Value) -> serde_json::Value {
    if let Some(first) = schema["enum"].get(0).or_else(|| schema.get("const")) {
        return first.clone();
    }
    if let Some(form) = schema["anyOf"].get(0) {
        return some_value(form);
    }
    match schema["type"].as_str() {
        Some("integer" | "number") => schema["minimum"]
            .as_i64()
            .map_or_else(|| json!(1), |least| json!(least)),
        Some("boolean") => json!(true),
        Some("array") => json!([some_value(&schema["items"])]),
        Some("object") => {
            let needed = schema["required"].as_array().into_iter().flatten();
            let parts: serde_json::Map<_, _> = needed
                .filter_map(serde_json::Value::as_str)
                .map(|name| (name.to_owned(), some_value(&schema["properties"][name])))
                .collect();
            serde_json::Value::Object(parts)
        }
        _ => json!("x"),
    }
}

#[test]
fn buddys_tools_are_for_chats_and_wait_for_the_owner_when_they_act() {
    let card = default_card();
    let clean = TaintState::default();
    let tools: Vec<_> = catalog()
        .iter()
        .filter(|spec| spec.domain == "computer")
        .collect();
    assert_eq!(tools.len(), 24);
    for spec in tools {
        let desktop = spec.id.as_desktop_action().unwrap();
        assert_eq!(
            desktop.desktop_tool_and_action(),
            (spec.full_name().as_str(), None)
        );
        assert!(
            !spec.offered_to_caller(CallerKind::Bot),
            "{}",
            spec.full_name()
        );
        assert!(
            spec.offered_to_caller(CallerKind::OrdinaryChat),
            "{}",
            spec.full_name()
        );

        let schema = input_schema(spec);
        let params: serde_json::Map<_, _> = spec
            .required_fields
            .iter()
            .map(|field| {
                (
                    (*field).to_owned(),
                    some_value(&schema["properties"][field]),
                )
            })
            .collect();
        let params = serde_json::Value::Object(params);
        let decide = |caller, mode| {
            evaluate_call(&input(
                caller,
                mode,
                (spec.domain, spec.action),
                &params,
                &clean,
                &card,
            ))
        };
        for mode in [PermissionMode::Ask, PermissionMode::ApprovedAhead] {
            let decision = decide(CallerKind::OrdinaryChat, mode);
            if spec.read_only() {
                assert_eq!(decision, GateDecision::Allow, "{}", spec.full_name());
            } else {
                assert!(
                    matches!(decision, GateDecision::Ask { .. }),
                    "{}",
                    spec.full_name()
                );
            }
        }
        assert!(matches!(
            decide(CallerKind::Bot, PermissionMode::Bypass),
            GateDecision::Deny { .. }
        ));
    }
}

#[test]
fn only_a_bot_can_ask_its_owner_to_sign_in() {
    let params = json!({ "url": "https://canvas.school.edu/login", "why": "To read the grades" });
    let spec = lookup("browser", "sign_in").unwrap();
    assert!(spec.offered_to_caller(CallerKind::Bot));
    assert!(!spec.offered_to_caller(CallerKind::OrdinaryChat));
    let decision = evaluate_call(&input(
        CallerKind::OrdinaryChat,
        PermissionMode::Bypass,
        ("browser", "sign_in"),
        &params,
        &TaintState::default(),
        &default_card(),
    ));
    assert!(
        matches!(decision, GateDecision::Deny { .. }),
        "{decision:?}"
    );
}

#[test]
fn a_schema_lists_the_values_an_action_takes() {
    let field = |domain: &str, action: &str, field: &str| {
        input_schema(lookup(domain, action).unwrap())["properties"][field].clone()
    };
    assert_eq!(
        field("app", "settings_update", "key")["enum"],
        json!(crate::tools::writable_setting_allowlist())
    );
    assert_eq!(
        field("app", "settings_update", "value")["type"],
        json!(["string", "number", "boolean"])
    );
    assert_eq!(field("files", "tag", "tags")["items"]["type"], "string");
    assert_eq!(
        field("orchestration", "reset", "scope")["enum"],
        json!(["tasks", "messages", "all"])
    );
    assert_eq!(
        field("orchestration", "send", "priority")["enum"],
        json!(["normal", "high", "urgent"])
    );
    assert_eq!(
        field("orchestration", "worker-start", "worktree")["enum"],
        json!(["new-child", "new-top-level"])
    );
    for action in ["task-list", "task-update", "gate-list"] {
        assert!(
            field("orchestration", action, "status")["enum"].is_array(),
            "{action}"
        );
    }
}

#[test]
fn generated_catalog_files_are_up_to_date() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Err(drifted) = crate::tools::check_generated_files(manifest_dir) {
        panic!(
            "Generated catalog files are out of date (run `cargo run -p misty-agents --bin export_actions_catalog`):\n- {}",
            drifted.join("\n- ")
        );
    }
}
