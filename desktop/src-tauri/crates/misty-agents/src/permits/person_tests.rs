use serde_json::json;

use super::*;
use crate::tools::lookup;

fn me() -> Line {
    Line {
        who: vec![Who {
            provider: "codex".into(),
            chat: "c1".into(),
            ..Who::default()
        }],
        started_by: StartedBy::Person,
    }
}

fn spec(domain: &str, action: &str) -> &'static ActionSpec {
    lookup(domain, action).unwrap()
}

fn says(permit: &PersonPermit, tool: (&str, &str), input: Value, by: StartedBy) -> Said {
    let line = Line {
        started_by: by,
        ..me()
    };
    permit.says(&line, lookup(tool.0, tool.1).unwrap(), &input)
}

fn holding(reach: Reach, answer: Answer) -> Part {
    Part {
        reach: [(reach, answer)].into(),
        ..Part::default()
    }
}

fn file() -> (tempfile::TempDir, PermitFile) {
    let folder = tempfile::tempdir().unwrap();
    let file = PermitFile::at(folder.path());
    (folder, file)
}

#[test]
fn everything_is_open_at_first_and_nothing_may_be_spent() {
    let (_folder, file) = file();
    let permit = file.read().unwrap();
    for reach in Reach::ALL {
        assert_eq!(permit.reaches(&me(), reach), Answer::Yes);
    }
    assert_eq!(file.spend(&me(), 1, "USD", "shop").unwrap(), Spend::Ask);
}

#[test]
fn a_place_is_told_from_what_a_call_names() {
    let open = |url: &str| reaches_of(lookup("browser", "open").unwrap(), &json!({ "url": url }));
    assert_eq!(open("http://localhost:5173/a"), [Reach::LocalServers]);
    assert_eq!(open("http://127.0.0.1:3000"), [Reach::LocalServers]);
    assert_eq!(open("https://localhost.example.com"), [Reach::Websites]);
    let click = lookup("computer", "left_click").unwrap();
    assert_eq!(reaches_of(click, &json!({})), [Reach::Screen]);
}

#[test]
fn an_exception_only_holds_its_own_agent_and_only_tighter() {
    let permit = PersonPermit {
        everyone: holding(Reach::Screen, Answer::Ask),
        exceptions: vec![
            Exception {
                whom: Whom::Provider("codex".into()),
                name: String::new(),
                part: holding(Reach::Screen, Answer::Yes),
            },
            Exception {
                whom: Whom::Chat("c2".into()),
                name: String::new(),
                part: holding(Reach::Screen, Answer::No),
            },
        ],
        ..PersonPermit::default()
    };
    assert_eq!(permit.reaches(&me(), Reach::Screen), Answer::Ask);
    let mut helper = me();
    helper.who.push(Who {
        chat: "c2".into(),
        ..Who::default()
    });
    assert_eq!(permit.reaches(&helper, Reach::Screen), Answer::No);
}

#[test]
fn a_project_covers_the_folders_in_it_and_no_name_like_it() {
    let project = Whom::Project("/work/app".into());
    let inside = ["/work/app/src".to_owned()];
    let beside = ["/work/app-two".to_owned()];
    let who = |folders: &[String]| Who {
        folders: folders.to_vec(),
        ..Who::default()
    };
    assert!(project.is(&who(&inside)));
    assert!(!project.is(&who(&beside)));
}

#[test]
fn work_that_began_without_the_person_can_be_held_to_looking() {
    let permit = PersonPermit {
        everyone: Part {
            alone: Some(Answer::No),
            ..Part::default()
        },
        ..PersonPermit::default()
    };
    let write = ("files", "delete");
    let input = json!({ "path": "a" });
    assert_eq!(
        says(&permit, write, input.clone(), StartedBy::Person),
        Said::Yes
    );
    assert!(matches!(
        says(&permit, write, input, StartedBy::Automation),
        Said::No(_)
    ));
    let look = says(
        &permit,
        ("computers", "list"),
        json!({}),
        StartedBy::Mention,
    );
    assert_eq!(look, Said::Yes);
}

#[test]
fn a_yes_ends_with_its_chat_and_its_date() {
    let about = json!({ "action": "a" });
    let yes = |chat: &str, until| Yes {
        id: "y".into(),
        label: String::new(),
        about: about.clone(),
        chat: chat.into(),
        since: 0,
        until,
    };
    let permit = |yes| PersonPermit {
        yeses: vec![yes],
        ..PersonPermit::default()
    };
    let counts = |yes| permit(yes).counting("c9", 50).count();
    assert_eq!(counts(yes("", None)), 1);
    assert_eq!(counts(yes("c9", Some(51))), 1);
    assert_eq!(counts(yes("c1", None)), 0);
    assert_eq!(counts(yes("", Some(50))), 0);
}

#[test]
fn many_small_purchases_never_pass_the_month() {
    let (_folder, file) = file();
    file.change(|permit| {
        permit.everyone.month_cents = Some(1_000);
        permit.everyone.purchase_cents = Some(600);
    })
    .unwrap();
    assert_eq!(file.spend(&me(), 601, "USD", "shop").unwrap(), Spend::Ask);
    assert_eq!(file.spend(&me(), 500, "EUR", "shop").unwrap(), Spend::Ask);
    assert_eq!(file.spend(&me(), 0, "USD", "shop").unwrap(), Spend::Ask);
    let Spend::Within(first) = file.spend(&me(), 600, "usd", "shop").unwrap() else {
        panic!("it fits");
    };
    assert_eq!(file.spend(&me(), 500, "USD", "shop").unwrap(), Spend::Ask);
    file.refund(&first).unwrap();
    assert!(matches!(
        file.spend(&me(), 500, "USD", "shop").unwrap(),
        Spend::Within(_)
    ));
}

#[test]
fn a_limit_for_one_agent_gives_nothing_by_itself() {
    let (_folder, file) = file();
    file.change(|permit| {
        permit.exceptions.push(Exception {
            whom: Whom::Provider("codex".into()),
            name: String::new(),
            part: Part {
                month_cents: Some(5_000),
                ..Part::default()
            },
        });
    })
    .unwrap();
    assert_eq!(file.spend(&me(), 100, "USD", "shop").unwrap(), Spend::Ask);
}

#[test]
fn a_broken_file_asks_and_is_never_written_over() {
    let (folder, file) = file();
    std::fs::write(folder.path().join(FILE), "{").unwrap();
    assert_eq!(
        file.read_or_ask().reaches(&me(), Reach::Websites),
        Answer::Ask
    );
    assert!(file.change(|_| ()).is_err());
    assert!(file.spend(&me(), 1, "USD", "shop").is_err());
    assert_eq!(std::fs::read(folder.path().join(FILE)).unwrap(), b"{");
}

#[test]
fn the_record_gives_the_newest_first() {
    let (_folder, file) = file();
    for at in 1..=3 {
        file.record(&Done {
            at,
            action: "files.delete".into(),
            title: "Delete file".into(),
            target: String::new(),
            provider: "codex".into(),
            chat: "c1".into(),
            by: "permit".into(),
            result: "done".into(),
        });
    }
    let seen: Vec<u64> = file
        .recorded(2)
        .unwrap()
        .iter()
        .map(|done| done.at)
        .collect();
    assert_eq!(seen, [3, 2]);
}

#[test]
fn starting_an_agent_on_another_computer_is_going_there() {
    let start = spec("agents", "start");
    let here = json!({ "tasks": [{ "task": "Fix it" }] });
    assert!(!reaches_of(start, &here).contains(&Reach::OtherComputers));
    for field in ["targetHostId", "hostId", "target_host_id"] {
        let there = json!({ "tasks": [{ "task": "Fix it" }, { "task": "Too", field: "MAC-2" }] });
        assert!(
            reaches_of(start, &there).contains(&Reach::OtherComputers),
            "{field}"
        );
        assert_eq!(computers_of(&there), ["mac-2"]);
    }
}

#[test]
fn the_persons_own_tabs_are_a_place_of_their_own() {
    let read = spec("browser", "read");
    assert_eq!(
        reaches_of(read, &json!({ "tabId": "page-1" })),
        [Reach::SignedInTabs]
    );
    assert!(reaches_of(read, &json!({ "tabId": "agent-1" })).is_empty());
    assert_eq!(
        reaches_of(spec("browser", "pages"), &json!({ "mine": true })),
        [Reach::SignedInTabs]
    );
}

#[test]
fn only_what_lets_agents_do_more_loosens_the_permit() {
    let open = Part::default();
    let tight = Part {
        reach: [(Reach::Screen, Answer::Ask)].into(),
        alone: Some(Answer::No),
        month_cents: Some(1_000),
        purchase_cents: Some(500),
    };
    // A limit for everyone is money they didn't have before, while one in an exception takes some away.
    assert!(tight.loosens(&open, true));
    assert!(!tight.loosens(&open, false));
    assert!(open.loosens(&tight, false));
    assert!(!tight.loosens(&tight, true));
    let more = Part {
        purchase_cents: None,
        ..tight.clone()
    };
    assert!(more.loosens(&tight, true) && !tight.loosens(&more, true));
}
