use serde_json::json;

use crate::tools::{
    evaluate_call, lookup, need_of, ActionSafety, BotCardScope, CallerKind, GateDecision,
    GateInput, PermissionMode, PermitDecision, TaintState, Verdict,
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
    // The Space's document says yes, so only the card can hold this back.
    let need = need_of("teams", action, &params).unwrap();
    let document = PermitDecision {
        page: need.page,
        rule: need.rule.into(),
        space_id: "spc_harbor".into(),
        space_name: "Harbor".into(),
        verdict: Verdict::Yes,
        reason: String::new(),
        version: "1".into(),
        from: vec![],
        kept: false,
    };
    evaluate_call(&GateInput {
        caller: CallerKind::Bot,
        mode,
        domain: "teams",
        action,
        params: &params,
        taint: &TaintState::default(),
        card,
        target_bot_card: None,
        involved_teams: involved,
        script_is_approved: false,
        permit: Some(&document),
        tab_url: None,
    })
}

/// Whether only the mode still holds a call back: Ask asks before every change.
fn is_up_to_the_mode(decision: &GateDecision, mode: PermissionMode, action: &str) -> bool {
    let reads = lookup("teams", action).unwrap().safety == ActionSafety::Read;
    match decision {
        GateDecision::Allow => reads || mode != PermissionMode::Ask,
        GateDecision::Ask { add: None, .. } => !reads && mode == PermissionMode::Ask,
        _ => false,
    }
}

/// The teams a refused call would have needed, or none when it was refused outright.
fn missing(decision: &GateDecision) -> Option<Vec<String>> {
    match decision {
        GateDecision::Ask { add: Some(add), .. } => Some(add.projects.clone()),
        GateDecision::Deny { .. } => None,
        other => panic!("nothing held it back: {other:?}"),
    }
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
fn a_card_that_names_teams_asks_for_every_other_team_in_every_mode() {
    let card = card_with_teams();
    let cases = [
        ("get", json!({"teamId": "team_hr"})),
        ("setup_get", json!({"teamId": "team_hr"})),
        ("setup_update", json!({"teamId": "team_hr", "columns": []})),
        ("update", json!({"teamId": "team_hr", "name": "x"})),
        ("task_list", json!({"teamId": "team_hr"})),
        ("task_search", json!({"teamId": "team_hr", "query": "pay"})),
        ("task_create", json!({"teamId": "team_hr", "title": "x"})),
        // A label is on every team's tasks.
        ("label_manage", json!({"op": "create", "name": "Urgent"})),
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
            // Another team can be asked for. What names no team can't.
            let wanted = params["teamId"]
                .as_str()
                .filter(|id| !id.trim().is_empty() && !id.contains('/'));
            assert_eq!(
                missing(&decision),
                wanted.map(|id| vec![id.to_owned()]),
                "{action} {params} in {mode:?}"
            );
        }
        for (action, params) in [
            ("task_list", json!({"teamId": "team_web"})),
            ("task_search", json!({"teamId": "team_ops", "query": "pay"})),
            ("task_create", json!({"teamId": "team_web", "title": "x"})),
        ] {
            let decision = judge_team_tool(&card, mode, action, params, None);
            assert!(
                is_up_to_the_mode(&decision, mode, action),
                "{action} in {mode:?}"
            );
        }
    }
}

#[test]
fn a_card_that_names_teams_asks_for_the_others_a_task_or_project_belongs_to() {
    let card = card_with_teams();
    let ours: Vec<String> = vec!["team_web".into(), "team_ops".into()];
    let shared: Vec<String> = vec!["team_web".into(), "team_hr".into()];
    let cases = [
        ("task_get", json!({"taskId": "t_1"})),
        ("task_update", json!({"taskId": "t_1", "status": "done"})),
        ("task_update", json!({"taskId": "t_1", "projectId": "pr_1"})),
        ("task_move", json!({"taskId": "t_1", "afterTaskId": "t_2"})),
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
            // One team off the card is asked for. No team known, and nobody looked: refused.
            for (involved, asks) in [
                (Some(shared.as_slice()), Some(vec!["team_hr".to_owned()])),
                (Some(&[][..]), None),
                (None, None),
            ] {
                let decision = judge_team_tool(&card, mode, action, params.clone(), involved);
                assert_eq!(
                    missing(&decision),
                    asks,
                    "{action} {params} with {involved:?} in {mode:?}"
                );
            }
            let decision = judge_team_tool(&card, mode, action, params.clone(), Some(&ours));
            assert!(
                is_up_to_the_mode(&decision, mode, action),
                "{action} {params} in {mode:?}"
            );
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
            GateDecision::Ask { add: None, .. }
        ));
        assert!(matches!(
            judge_team_tool(&card, mode, "project_update_add", update, Some(&shared)),
            GateDecision::Ask { add: Some(_), .. }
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
                let named = ids
                    .as_array()
                    .is_some_and(|ids| ids.iter().all(serde_json::Value::is_string));
                assert_eq!(
                    missing(&decision),
                    named.then(|| vec!["team_hr".to_owned()]),
                    "{action} {ids} in {mode:?}"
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
            let decision = judge_team_tool(&card, PermissionMode::Ask, action, params, None);
            assert!(
                is_up_to_the_mode(&decision, PermissionMode::Ask, action),
                "{action}"
            );
        }
    }
}
