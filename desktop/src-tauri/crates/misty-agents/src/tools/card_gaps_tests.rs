use serde_json::{json, Value};

use super::*;
use crate::tools::{evaluate_call, CallerKind, GateDecision, TaintState};

fn judge(
    card: &BotCardScope,
    mode: PermissionMode,
    tool: (&str, &str),
    params: &Value,
    tab_url: Option<&str>,
) -> GateDecision {
    evaluate_call(&GateInput {
        caller: CallerKind::Bot,
        mode,
        domain: tool.0,
        action: tool.1,
        params,
        taint: &TaintState::default(),
        card,
        target_bot_card: None,
        involved_teams: None,
        script_is_approved: false,
        permit: None,
        tab_url,
    })
}

fn added(decision: GateDecision) -> CardAddition {
    match decision {
        GateDecision::Ask { add: Some(add), .. } => add,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_bot_asks_for_each_thing_the_first_time_and_has_it_after() {
    let ask = PermissionMode::Ask;
    let mut card = BotCardScope::default();
    let clone = json!({ "projectId": "/work/shop" });
    let add = added(judge(
        &card,
        ask,
        ("command", "clone_prepare"),
        &clone,
        None,
    ));
    assert_eq!(add.projects, ["/work/shop"]);
    card.extend(&add);
    assert_eq!(
        judge(&card, ask, ("command", "clone_prepare"), &clone, None),
        GateDecision::Allow
    );

    let run = json!({ "argv": ["npm", "test"], "networkHosts": ["Example.com"] });
    let add = added(judge(&card, ask, ("command", "run"), &run, None));
    assert!(add.command_line);
    assert_eq!(add.hosts, ["Example.com"]);
    card.extend(&add);
    assert_eq!(
        judge(&card, ask, ("command", "run"), &run, None),
        GateDecision::Allow
    );

    let open = json!({ "url": "https://github.com/a/b?c=d" });
    let add = added(judge(&card, ask, ("browser", "open"), &open, None));
    assert_eq!(add.sites[0].origin, "https://github.com");
    assert_eq!(add.sites[0].label, "github.com");
    card.extend(&add);
    assert_eq!(
        judge(&card, ask, ("browser", "open"), &open, None),
        GateDecision::Allow
    );

    let web = json!({ "url": "https://news.example", "mode": "open_web" });
    let add = added(judge(&card, ask, ("browser", "open"), &web, None));
    assert!(add.open_web && add.sites.is_empty());
}

#[test]
fn an_empty_list_of_spaces_means_every_space_and_a_list_means_only_those() {
    let list = json!({ "spaceId": "spc_b" });
    let all = BotCardScope::default();
    assert_eq!(
        judge(&all, PermissionMode::Ask, ("spaces", "info"), &list, None),
        GateDecision::Allow
    );
    let mut some = BotCardScope {
        allowed_spaces: vec!["spc_a".into()],
        ..BotCardScope::default()
    };
    for mode in [
        PermissionMode::Ask,
        PermissionMode::ApprovedAhead,
        PermissionMode::Bypass,
    ] {
        let add = added(judge(&some, mode, ("spaces", "info"), &list, None));
        assert_eq!(add.spaces, ["spc_b"]);
    }
    some.extend(&CardAddition {
        spaces: vec!["spc_b".into()],
        ..CardAddition::default()
    });
    assert_eq!(some.allowed_spaces, ["spc_a", "spc_b"]);
    let mut all = all;
    all.extend(&CardAddition {
        spaces: vec!["spc_b".into()],
        ..CardAddition::default()
    });
    assert!(all.allowed_spaces.is_empty());
}

#[test]
fn clicking_is_asked_for_by_site_outside_full_access() {
    let click = json!({ "tabId": "t", "selector": "a" });
    let card = BotCardScope {
        allowed_sites: vec!["https://github.com".into()],
        ..BotCardScope::default()
    };
    let judged = |mode| {
        let tab = Some("https://github.com/a");
        judge(&card, mode, ("browser", "click"), &click, tab)
    };
    for mode in [PermissionMode::Ask, PermissionMode::ApprovedAhead] {
        assert!(added(judged(mode)).sites[0].click_allowed);
    }
    assert_eq!(judged(PermissionMode::Bypass), GateDecision::Allow);
}

#[test]
fn an_addition_is_written_the_way_the_screens_read_it() {
    let add = CardAddition {
        sites: vec![SiteAddition {
            origin: "https://github.com".into(),
            label: "github.com".into(),
            mode: SiteMode::MySites,
            click_allowed: false,
        }],
        command_line: true,
        ..CardAddition::default()
    };
    assert_eq!(
        serde_json::to_value(&add).unwrap(),
        json!({
            "sites": [{ "origin": "https://github.com", "label": "github.com", "mode": "my_sites" }],
            "command_line": true,
        })
    );
}

#[test]
fn a_site_is_read_without_the_sign_in_in_its_address() {
    assert_eq!(
        site_origin("HTTPS://me:pw@GitHub.com:8443/x#y"),
        "https://github.com:8443"
    );
    assert_eq!(
        extract_host("https://github.com@evil.example/"),
        "evil.example"
    );
    assert_eq!(extract_host("github.com/a"), "github.com");
}
