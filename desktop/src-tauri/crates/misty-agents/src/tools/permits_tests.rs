use serde_json::json;

use super::*;
use crate::tools::{catalog, ActionSafety, FixedLimit};

fn asked<'a>(need: Need, own: &'a Rules, space: Option<&'a Rules>) -> PermitInput<'a> {
    PermitInput {
        need,
        space_id: if space.is_some() { "spc_a" } else { "" },
        space_name: if space.is_some() { "Harbor" } else { "" },
        place: None,
        space,
        own,
        version: "3",
        speaks: false,
        own_chat: false,
        audience: ResultAudience::OwnerOnly,
        kept: false,
        sources: &[],
        changes_this_hour: 0,
    }
}

fn source(space_id: &str, page: Page, private: bool, share_outside: RuleValue) -> ReadSource {
    ReadSource {
        space_id: space_id.to_owned(),
        name: space_id.to_owned(),
        page,
        place: String::new(),
        private,
        share_outside,
    }
}

#[test]
fn every_tool_follows_every_setting_of_its_page() {
    for spec in catalog() {
        let params = json!({});
        let Some(need) = need_of(spec.domain, spec.action, &params) else {
            continue;
        };
        for value in [RuleValue::Yes, RuleValue::Ask, RuleValue::No] {
            let set = |mut rules: Rules| {
                if need.reads() {
                    rules.read = value;
                } else {
                    assert!(
                        rules.change.insert(need.rule.to_owned(), value).is_some(),
                        "{} names a group its page doesn't have",
                        spec.full_name()
                    );
                }
                rules
            };
            let yes = Rules::own_defaults(need.page);
            let decided = if need.page.is_space() {
                let space = set(Rules::defaults(need.page));
                decide(&asked(need, &yes, Some(&space)))
            } else {
                decide(&asked(need, &set(yes), None))
            };
            assert_eq!(
                decided.verdict,
                Verdict::from(value),
                "{}",
                spec.full_name()
            );
            assert_eq!(decided.reason.is_empty(), value == RuleValue::Yes);
        }
    }
}

#[test]
fn a_tool_that_changes_something_never_counts_as_reading() {
    for spec in catalog() {
        let Some(need) = need_of(spec.domain, spec.action, &json!({})) else {
            continue;
        };
        if spec.safety == ActionSafety::Read {
            // Asking another Bot only reads, but it is a change of what works for the owner.
            assert!(
                need.reads() || spec.full_name() == "bots.ask",
                "{}",
                spec.full_name()
            );
        } else if need.reads() {
            assert!(
                matches!(spec.fixed_limit, FixedLimit::Speaks | FixedLimit::Never),
                "{} changes something but only needs reading",
                spec.full_name()
            );
        }
    }
}

#[test]
fn saving_over_a_file_is_an_edit_and_an_export_with_a_name_makes_one() {
    let need = |domain, action, params: Value| need_of(domain, action, &params).unwrap().rule;
    assert_eq!(need("library", "save", json!({ "name": "a" })), "create");
    assert_eq!(
        need(
            "library",
            "save",
            json!({ "name": "a", "artifactId": "art_1" })
        ),
        "edit"
    );
    assert_eq!(need("docs", "export", json!({})), READ);
    assert_eq!(need("docs", "export", json!({ "saveName": "a" })), "create");
}

#[test]
fn the_strictest_of_space_place_and_own_wins() {
    let need = need_of("spaces", "messages_read", &json!({})).unwrap();
    let mut space = Rules::from_json(
        Page::Social,
        &json!({ "places": { "channel:c1": { "read": "no" }, "channel:c2": { "read": "ask" } } }),
    );
    let mut own = Rules::own_defaults(Page::Social);
    let decided = |place: &str, own: &Rules, space: &Rules| {
        let mut input = asked(need, own, Some(space));
        input.place = Some(place);
        decide(&input).verdict
    };
    assert_eq!(decided("channel:c1", &own, &space), Verdict::No);
    assert_eq!(decided("channel:c2", &own, &space), Verdict::Ask);
    assert_eq!(decided("channel:c3", &own, &space), Verdict::Yes);
    own.read = RuleValue::No;
    assert_eq!(decided("channel:c3", &own, &space), Verdict::No);
    own.read = RuleValue::Yes;
    space.read = RuleValue::Ask;
    assert_eq!(decided("channel:c3", &own, &space), Verdict::Ask);

    // Owner's per-place rules are also enforced when stricter than the Space's rules.
    space.read = RuleValue::Yes;
    own = Rules::own_from_json(
        Page::Social,
        &json!({ "places": { "channel:c3": { "read": "no" }, "channel:c4": { "read": "ask" } } }),
    );
    assert_eq!(decided("channel:c3", &own, &space), Verdict::No);
    assert_eq!(decided("channel:c4", &own, &space), Verdict::Ask);
    assert_eq!(decided("channel:c5", &own, &space), Verdict::Yes);
}

#[test]
fn place_of_extracts_work_workspace_and_own_places_enforce_stricter_rules() {
    assert_eq!(
        place_of(Page::Work, &json!({ "workspaceId": "ws_42" })),
        Some("workspace:ws_42".to_owned())
    );
    assert_eq!(place_of(Page::Work, &json!({ "workspaceId": "   " })), None);
    assert_eq!(place_of(Page::Work, &json!({})), None);

    let need = Need {
        page: Page::Work,
        rule: "push",
    };
    let space = Rules::from_json(Page::Work, &json!({ "change": { "push": "yes" } }));
    let own = Rules::own_from_json(
        Page::Work,
        &json!({ "places": { "workspace:ws_42": { "change": "no" } } }),
    );
    let mut input = asked(need, &own, Some(&space));
    input.place = Some("workspace:ws_42");
    assert_eq!(decide(&input).verdict, Verdict::No);
    input.place = Some("workspace:ws_other");
    assert_eq!(decide(&input).verdict, Verdict::Yes);
}

#[test]
fn a_no_to_sharing_outside_holds_only_outside_that_space() {
    let need = need_of("teams", "task_create", &json!({})).unwrap();
    let own = Rules::own_defaults(Page::Tasks);
    let mut space = Rules::defaults(Page::Tasks);
    space.change.insert("create".into(), RuleValue::Yes);
    let read = [source("spc_b", Page::Social, false, RuleValue::No)];
    let mut input = asked(need, &own, Some(&space));
    input.audience = ResultAudience::SpaceMembers;
    input.sources = &read;
    let decided = decide(&input);
    assert_eq!(decided.verdict, Verdict::No);
    assert_eq!(decided.from[0].space_id, "spc_b");

    let same = [source("spc_a", Page::Social, false, RuleValue::No)];
    input.sources = &same;
    assert_eq!(decide(&input).verdict, Verdict::Yes);
    // Leaving Misty is outside for every Space.
    input.audience = ResultAudience::External;
    assert_eq!(decide(&input).verdict, Verdict::No);
    // Reading more never shares anything.
    let mut reading = asked(
        need_of("teams", "task_get", &json!({})).unwrap(),
        &own,
        Some(&space),
    );
    reading.sources = &read;
    assert_eq!(decide(&reading).verdict, Verdict::Yes);
}

#[test]
fn private_things_ask_before_other_people_see_them_even_in_the_same_space() {
    let need = need_of("teams", "task_create", &json!({})).unwrap();
    let own = Rules::own_defaults(Page::Tasks);
    let mut space = Rules::defaults(Page::Tasks);
    space.change.insert("create".into(), RuleValue::Yes);
    let mut input = asked(need, &own, Some(&space));
    input.audience = ResultAudience::SpaceMembers;
    for read in [
        source("", Page::Memory, true, RuleValue::Yes),
        source("spc_a", Page::Social, true, RuleValue::Yes),
    ] {
        let read = [read];
        let decided = decide(&PermitInput {
            sources: &read,
            ..input.clone()
        });
        assert_eq!(decided.verdict, Verdict::Ask);
        assert_eq!(decided.from.len(), 1);
    }
}

#[test]
fn private_things_may_go_where_only_the_owner_looks_but_not_out_of_their_space() {
    let need = need_of("library", "save", &json!({ "name": "week.md" })).unwrap();
    let own = Rules::own_defaults(Page::Library);
    let mut space = Rules::defaults(Page::Library);
    space.change.insert("create".into(), RuleValue::Yes);
    let mut input = asked(need, &own, Some(&space));
    input.audience = ResultAudience::SpaceMembers;
    let cases = [
        (
            source("", Page::Calendar, true, RuleValue::Ask),
            Verdict::Yes,
        ),
        (
            source("spc_a", Page::Social, true, RuleValue::Yes),
            Verdict::Yes,
        ),
        (
            source("spc_b", Page::Social, false, RuleValue::Ask),
            Verdict::Ask,
        ),
        (
            source("spc_b", Page::Social, false, RuleValue::No),
            Verdict::No,
        ),
    ];
    for (read, verdict) in cases {
        let read = [read];
        let decided = |kept| {
            decide(&PermitInput {
                sources: &read,
                kept,
                ..input.clone()
            })
        };
        assert_eq!(decided(true).verdict, verdict, "{read:?}");
        assert_ne!(decided(false).verdict, Verdict::Yes, "{read:?}");
    }
}

#[test]
fn a_page_says_yes_until_someone_changes_it() {
    for page in Page::ALL {
        for rules in [Rules::defaults(page), Rules::own_defaults(page)] {
            let changes = rules.change.values().chain([&rules.read]);
            assert!(changes.into_iter().all(|value| *value == RuleValue::Yes));
            assert_eq!(rules.changes_per_hour, 0);
        }
        // What was read in a Space isn't sent to another one without asking.
        let asks = Rules::defaults(page).share_outside == RuleValue::Ask;
        assert_eq!(asks, page.is_space(), "{page:?}");
        assert_eq!(Rules::own_defaults(page).share_outside, RuleValue::Yes);
    }
}

#[test]
fn in_the_owners_own_chat_nothing_asks_again_about_what_is_theirs() {
    let need = need_of("spaces", "message_send", &json!({})).unwrap();
    let own = Rules::own_defaults(Page::Social);
    let space = Rules::defaults(Page::Social);
    let mut input = asked(need, &own, Some(&space));
    input.audience = ResultAudience::SpaceMembers;
    input.speaks = true;
    for (source, in_own_chat) in [
        (source("", Page::Memory, true, RuleValue::Yes), Verdict::Yes),
        (source("", Page::Memory, true, RuleValue::No), Verdict::No),
        (
            source("spc_a", Page::Social, true, RuleValue::Yes),
            Verdict::Ask,
        ),
        (
            source("spc_b", Page::Social, false, RuleValue::Ask),
            Verdict::Ask,
        ),
    ] {
        let read = [source];
        let decided = |own_chat| {
            decide(&PermitInput {
                sources: &read,
                own_chat,
                ..input.clone()
            })
        };
        assert_eq!(decided(true).verdict, in_own_chat, "{read:?}");
        assert_ne!(decided(false).verdict, Verdict::Yes, "{read:?}");
    }
}

#[test]
fn an_hour_of_changes_is_counted_and_a_no_stays_a_no() {
    let need = need_of("teams", "task_update", &json!({})).unwrap();
    let own = Rules::own_defaults(Page::Tasks);
    let mut space = Rules::defaults(Page::Tasks);
    let mut input = asked(need, &own, Some(&space));
    input.changes_this_hour = 10_000;
    assert_eq!(decide(&input).verdict, Verdict::Yes);
    space.changes_per_hour = 60;
    let mut input = asked(need, &own, Some(&space));
    input.changes_this_hour = 60;
    assert_eq!(decide(&input).verdict, Verdict::LimitReached);
    space.change.insert("edit".into(), RuleValue::No);
    let mut input = asked(need, &own, Some(&space));
    input.changes_this_hour = 60;
    assert_eq!(decide(&input).verdict, Verdict::No);
}

#[test]
fn rules_that_cannot_be_trusted_ask_and_words_that_cannot_be_read_refuse() {
    for page in Page::ALL {
        let rules = Rules::untrusted(page);
        assert_eq!(rules.read, RuleValue::Yes);
        assert_eq!(rules.share_outside, RuleValue::Ask);
        assert!(rules.change.values().all(|value| *value == RuleValue::Ask));
    }
    let odd = Rules::own_from_json(
        Page::MyWork,
        &json!({ "change": { "push": "sure" }, "read": 1 }),
    );
    assert_eq!(odd.value("push", None), RuleValue::No);
    assert_eq!(odd.value(READ, None), RuleValue::No);
    // Whoever may not read a page may not change it either, even when that change group kept its default.
    assert_eq!(odd.change.get("commands"), Some(&RuleValue::Yes));
    assert_eq!(odd.value("commands", None), RuleValue::No);
    assert_eq!(odd.value("made_up", None), RuleValue::No);

    let odd_change = Rules::own_from_json(Page::MyWork, &json!({ "change": { "push": "sure" } }));
    assert_eq!(odd_change.value("push", None), RuleValue::No);
    assert_eq!(odd_change.value(READ, None), RuleValue::Yes);
    assert_eq!(odd_change.value("commands", None), RuleValue::Yes);
    assert_eq!(odd_change.value("made_up", None), RuleValue::No);
}

#[test]
fn an_owner_document_is_signed_with_sorted_keys() {
    let payload = own_permit_payload(
        Page::MyWork,
        4,
        &json!({ "share_outside": "yes", "change": { "push": "ask", "commands": "yes" } }),
    );
    assert_eq!(
        String::from_utf8(payload).unwrap(),
        r#"{"page":"my_work","revision":4,"rules":{"change":{"commands":"yes","push":"ask"},"share_outside":"yes"}}"#
    );
}

#[test]
fn the_stricter_of_two_decisions_wins_and_keeps_what_both_would_carry() {
    let make = |verdict, space: &str| PermitDecision {
        page: Page::Tasks,
        rule: "create".into(),
        space_id: "spc_a".into(),
        space_name: String::new(),
        verdict,
        reason: String::new(),
        version: String::new(),
        from: vec![CarriedFrom {
            space_id: space.into(),
            name: String::new(),
            page: "social".into(),
        }],
        kept: false,
    };
    let both = make(Verdict::Ask, "spc_b").stricter(make(Verdict::No, "spc_c"));
    assert_eq!(both.verdict, Verdict::No);
    assert_eq!(both.from.len(), 2);
}

#[test]
fn a_read_that_shows_others_something_counts_what_was_read_as_the_server_does() {
    let own = Rules::own_defaults(Page::Library);
    let space = Rules::defaults(Page::Library);
    let need = Need {
        page: Page::Library,
        rule: READ,
    };
    let mut input = asked(need, &own, Some(&space));
    let read = [source("", Page::Memory, true, RuleValue::Yes)];
    input.sources = &read;
    for (audience, verdict) in [
        (ResultAudience::OwnerOnly, Verdict::Yes),
        (ResultAudience::External, Verdict::Ask),
    ] {
        input.audience = audience;
        assert_eq!(decide(&input).verdict, verdict, "{audience:?}");
    }
}
