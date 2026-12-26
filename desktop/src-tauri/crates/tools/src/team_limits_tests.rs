use serde_json::json;

use crate::{
    evaluate_call, lookup, BotCardScope, CallerKind, GateDecision, GateInput, PermissionMode,
    TaintState,
};

fn default_card() -> BotCardScope {
    BotCardScope {
        allowed_spaces: vec!["spc_harbor".into()],
        ..BotCardScope::default()
    }
}

/// Asks the gate about a `teams` tool in a Space on the card. `involved` is what the host found behind the ids.
fn judge_team_tool(
    card: &BotCardScope,
    mode: PermissionMode,
    action: &str,
    mut params: serde_json::Value,
    involved: Option<&[String]>,
) -> GateDecision {
    params["spaceId"] = json!("spc_harbor");
    evaluate_call(&GateInput {
        caller: CallerKind::Bot,
        mode,
        domain: "teams",
        action,
        params: &params,
        taint: &TaintState::default(),
        card,
        target_bot_card: None,
        target_is_public_memory: false,
        involved_teams: involved,
        automation_has_script: false,
        script_is_approved: false,
    })
}

const EVERY_MODE: [PermissionMode; 3] = [
    PermissionMode::Ask,
    PermissionMode::ApprovedAhead,
    PermissionMode::Bypass,
];

/// Keeps its Bot to team_web and team_ops, and approves everything ahead that a card can approve.
fn card_with_teams() -> BotCardScope {
    BotCardScope {
        allowed_projects: vec!["/work/shop".into(), "team_web".into(), "team_ops".into()],
        approved_actions: vec!["teams".into()],
        ..default_card()
    }
}

#[test]
fn a_card_that_names_teams_refuses_every_other_team_in_every_mode() {
    let card = card_with_teams();
    let cases = [
        ("get", json!({"teamId": "team_hr"})),
        ("setup_get", json!({"teamId": "team_hr"})),
        ("setup_update", json!({"teamId": "team_hr", "columns": []})),
        ("update", json!({"teamId": "team_hr", "name": "x"})),
        ("task_list", json!({"teamId": "team_hr"})),
        ("task_search", json!({"teamId": "team_hr", "query": "pay"})),
        ("task_create", json!({"teamId": "team_hr", "title": "x"})),
        ("label_manage", json!({"teamId": "team_hr", "op": "create"})),
        // Without a team these two would answer with every team's tasks.
        ("task_list", json!({})),
        ("task_list", json!({"teamId": " "})),
        ("task_list", json!({"teamId": 7})),
        ("task_search", json!({"query": "pay"})),
        ("task_create", json!({"teamId": ["team_web"], "title": "x"})),
        // A folder on the card is no team.
        ("task_list", json!({"teamId": "/work/shop"})),
    ];
    for mode in EVERY_MODE {
        for (action, params) in &cases {
            let decision = judge_team_tool(&card, mode, action, params.clone(), None);
            assert!(
                matches!(decision, GateDecision::Deny { .. }),
                "{action} {params} in {mode:?}: {decision:?}"
            );
        }
        for (action, params) in [
            ("task_list", json!({"teamId": "team_web"})),
            ("task_search", json!({"teamId": "team_ops", "query": "pay"})),
            ("task_create", json!({"teamId": "team_web", "title": "x"})),
        ] {
            assert_eq!(
                judge_team_tool(&card, mode, action, params, None),
                GateDecision::Allow,
                "{action} in {mode:?}"
            );
        }
    }
}

#[test]
fn a_card_that_names_teams_refuses_a_task_or_project_that_reaches_past_them() {
    let card = card_with_teams();
    let ours: Vec<String> = vec!["team_web".into(), "team_ops".into()];
    let shared: Vec<String> = vec!["team_web".into(), "team_hr".into()];
    let cases = [
        ("task_get", json!({"taskId": "t_1"})),
        ("task_update", json!({"taskId": "t_1", "status": "done"})),
        ("task_update", json!({"taskId": "t_1", "projectId": "pr_1"})),
        ("task_move", json!({"taskId": "t_1", "rank": "t_2"})),
        ("task_duplicate", json!({"taskId": "t_1"})),
        (
            "task_link_add",
            json!({"taskId": "t_1", "url": "https://a.test"}),
        ),
        (
            "task_relation_add",
            json!({"taskId": "t_1", "relatedTaskId": "t_2", "kind": "blocks"}),
        ),
        (
            "task_list",
            json!({"teamId": "team_web", "projectId": "pr_1"}),
        ),
        (
            "task_create",
            json!({"teamId": "team_web", "title": "x", "projectId": "pr_1"}),
        ),
        (
            "task_create",
            json!({"teamId": "team_web", "title": "x", "parentTaskId": "t_9"}),
        ),
        ("project_get", json!({"projectId": "pr_1"})),
        (
            "project_update",
            json!({"projectId": "pr_1", "status": "completed"}),
        ),
    ];
    for mode in EVERY_MODE {
        for (action, params) in &cases {
            // One team off the card, no team known, and nobody looked: all refused.
            for involved in [Some(shared.as_slice()), Some(&[][..]), None] {
                let decision = judge_team_tool(&card, mode, action, params.clone(), involved);
                assert!(
                    matches!(decision, GateDecision::Deny { .. }),
                    "{action} {params} with {involved:?} in {mode:?}: {decision:?}"
                );
            }
            let allowed = judge_team_tool(&card, mode, action, params.clone(), Some(&ours));
            // A card covers a project's own changes only when they were approved ahead.
            if mode == PermissionMode::Ask && *action == "project_update" {
                assert!(matches!(allowed, GateDecision::Ask { .. }), "{allowed:?}");
            } else {
                assert_eq!(
                    allowed,
                    GateDecision::Allow,
                    "{action} {params} in {mode:?}"
                );
            }
        }
        // Speaking for the owner asks each time, and only about work the Bot may reach.
        let update = json!({"projectId": "pr_1", "health": "on_track", "body": "Good"});
        assert!(matches!(
            judge_team_tool(
                &card,
                mode,
                "project_update_add",
                update.clone(),
                Some(&ours)
            ),
            GateDecision::Ask { .. }
        ));
        assert!(matches!(
            judge_team_tool(&card, mode, "project_update_add", update, Some(&shared)),
            GateDecision::Deny { .. }
        ));
    }
}

#[test]
fn a_card_that_names_teams_never_shares_a_project_with_another() {
    let card = card_with_teams();
    let ours: Vec<String> = vec!["team_web".into()];
    for mode in EVERY_MODE {
        for ids in [
            json!(["team_web", "team_hr"]),
            json!(["team_hr"]),
            json!([7]),
            json!("team_web"),
        ] {
            for (action, params) in [
                ("project_create", json!({"name": "Launch", "teamIds": ids})),
                (
                    "project_update",
                    json!({"projectId": "pr_1", "teamIds": ids}),
                ),
            ] {
                let decision = judge_team_tool(&card, mode, action, params, Some(&ours));
                assert!(
                    matches!(decision, GateDecision::Deny { .. }),
                    "{action} {ids} in {mode:?}: {decision:?}"
                );
            }
        }
    }
    let create = json!({"name": "Launch", "teamIds": ["team_web", "team_ops"]});
    assert_eq!(
        judge_team_tool(
            &card,
            PermissionMode::ApprovedAhead,
            "project_create",
            create,
            None
        ),
        GateDecision::Allow
    );
}

#[test]
fn a_card_without_teams_goes_by_its_spaces() {
    for allowed_projects in [
        vec![],
        vec![
            "/work/shop".into(),
            "C:\\work\\shop".into(),
            "ssh:box:~".into(),
        ],
    ] {
        let card = BotCardScope {
            allowed_projects,
            ..default_card()
        };
        assert!(!card.limits_teams());
        for (action, params) in [
            ("task_list", json!({})),
            ("task_get", json!({"taskId": "t_1"})),
            (
                "task_create",
                json!({"teamId": "team_hr", "title": "x", "projectId": "pr_1"}),
            ),
            ("project_get", json!({"projectId": "pr_1"})),
        ] {
            assert_eq!(
                judge_team_tool(&card, PermissionMode::Ask, action, params, None),
                GateDecision::Allow,
                "{action}"
            );
        }
    }
}

#[test]
fn an_approval_from_before_teams_covers_nothing_new() {
    let card = BotCardScope {
        allowed_projects: vec![],
        approved_actions: vec![
            "projects".into(),
            "projects.create".into(),
            "projects.update".into(),
        ],
        ..default_card()
    };
    for (action, params) in [
        ("create", json!({"name": "Web"})),
        (
            "project_create",
            json!({"name": "Launch", "teamIds": ["team_web"]}),
        ),
        (
            "project_update",
            json!({"projectId": "pr_1", "status": "completed"}),
        ),
    ] {
        assert!(matches!(
            judge_team_tool(&card, PermissionMode::ApprovedAhead, action, params, None),
            GateDecision::Ask { .. }
        ));
    }
    assert!(lookup("projects", "create").is_none());
}
