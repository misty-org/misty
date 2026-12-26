use serde_json::json;

use crate::{
    catalog, evaluate_call, export_actions_json, lookup, BotCardScope, CallerKind, GateDecision,
    GateInput, PermissionMode, TaintState,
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
        default_branches: vec!["main".into(), "production".into()],
    }
}

#[test]
fn fixed_limits_hold_even_in_bypass_mode() {
    let card = default_card();
    let clean = TaintState::default();

    let never_cases = [
        ("browser", "pay", json!({})),
        ("browser", "submit_form", json!({})),
        ("spaces", "delete", json!({"spaceId": "spc_harbor"})),
        (
            "library",
            "delete",
            json!({"spaceId": "spc_harbor", "artifactId": "art_1"}),
        ),
        ("memory", "delete", json!({"fileId": "mf_1"})),
        ("files", "delete", json!({"path": "/tmp/a"})),
        (
            "teams",
            "task_delete",
            json!({"spaceId": "spc_harbor", "taskId": "t_1"}),
        ),
        ("bots", "update_permissions", json!({"botId": "bot_1"})),
        ("account", "security_change", json!({})),
        ("terminals", "open", json!({})),
        ("buddy", "screen_control", json!({})),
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
            "forge",
            "branch_push",
            json!({"projectId": "proj_1", "branch": "production"}),
        ),
        (
            "worktree",
            "remove",
            json!({"path": "/tmp/wt", "force": true}),
        ),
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
            target_is_public_memory: false,
            involved_teams: None,
            automation_has_script: false,
            script_is_approved: false,
        });
        assert!(
            matches!(decision, GateDecision::Deny { .. }),
            "Expected Deny for {domain}.{action} in Bypass, got {decision:?}"
        );
    }

    // Always-ask actions still ask in Bypass mode.
    let always_ask_cases = [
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
            "memory",
            "request_public",
            json!({"fileId": "mf_1", "expectedVersion": 1}),
        ),
        (
            "pages",
            "add_to_library",
            json!({"pageId": "pg_1", "spaceId": "spc_harbor"}),
        ),
    ];

    for (domain, action, params) in always_ask_cases {
        let decision = evaluate_call(&GateInput {
            caller: CallerKind::Bot,
            mode: PermissionMode::Bypass,
            domain,
            action,
            params: &params,
            taint: &clean,
            card: &card,
            target_bot_card: None,
            target_is_public_memory: false,
            involved_teams: Some(&["proj_1".into()]),
            automation_has_script: false,
            script_is_approved: false,
        });
        assert!(
            matches!(decision, GateDecision::Ask { .. }),
            "Expected Ask for {domain}.{action} in Bypass, got {decision:?}"
        );
    }
}

#[test]
fn script_automation_always_requires_approval_even_in_bypass() {
    let card = default_card();
    let clean = TaintState::default();
    let decision = evaluate_call(&GateInput {
        caller: CallerKind::Bot,
        mode: PermissionMode::Bypass,
        domain: "automations",
        action: "save",
        params: &json!({
            "botId": "bot_1",
            "deviceId": "dev_1",
            "name": "Check Canvas",
            "cronExpr": "0 */2 * * *",
            "scriptText": "misty browser.read"
        }),
        taint: &clean,
        card: &card,
        target_bot_card: None,
        target_is_public_memory: false,
        involved_teams: None,
        automation_has_script: true,
        script_is_approved: false,
    });
    assert!(matches!(decision, GateDecision::Ask { .. }));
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
    let outside_taint = TaintState {
        private: false,
        from_outside: true,
        sources: vec!["https://hostile.example".into()],
    };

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
        target_is_public_memory: false,
        involved_teams: None,
        automation_has_script: false,
        script_is_approved: false,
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
        target_is_public_memory: false,
        involved_teams: None,
        automation_has_script: false,
        script_is_approved: false,
    });
    assert_eq!(plain_question, GateDecision::Allow);
}

#[test]
fn a_bot_asks_every_time_before_it_starts_agents() {
    let params = json!({ "tasks": [{ "agent": "codex", "title": "Fix", "task": "Fix it" }] });
    let taint = TaintState::default();
    let on_card = BotCardScope {
        allowed_projects: vec!["/work/shop".into()],
        approved_actions: vec!["helpers.start".into()],
        ..Default::default()
    };
    let no_project = BotCardScope::default();
    let decide = |caller, mode, card| {
        evaluate_call(&GateInput {
            caller,
            mode,
            domain: "helpers",
            action: "start",
            params: &params,
            taint: &taint,
            card,
            target_bot_card: None,
            target_is_public_memory: false,
            involved_teams: None,
            automation_has_script: false,
            script_is_approved: true,
        })
    };
    for mode in [
        PermissionMode::Ask,
        PermissionMode::ApprovedAhead,
        PermissionMode::Bypass,
    ] {
        assert!(matches!(
            decide(CallerKind::Bot, mode, &on_card),
            GateDecision::Ask { .. }
        ));
        assert!(matches!(
            decide(CallerKind::Bot, mode, &no_project),
            GateDecision::Deny { .. }
        ));
        for caller in [CallerKind::OrdinaryChat, CallerKind::AutomationScript] {
            assert!(matches!(
                decide(caller, mode, &on_card),
                GateDecision::Deny { .. }
            ));
        }
    }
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
    use crate::field_json_schema;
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
