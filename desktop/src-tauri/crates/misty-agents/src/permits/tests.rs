use super::*;

/// The server keeps the cases. The numbers are those of the table in the design, and 33 is for what the table leaves out.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shared {
    rights: BTreeMap<Group, Vec<String>>,
    narrow: Vec<Narrowed>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Narrowed {
    name: String,
    above: Given,
    asked: Given,
    want: Given,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    n: u32,
    name: String,
    permit: Permit,
    facts: Option<Facts>,
    rules: Vec<Rule>,
    call: Call,
    arrives: Option<Arrives>,
    /// What the guard has to say after this yes. Nothing tests it here.
    #[serde(rename = "guard")]
    _guard: Option<serde_json::Value>,
    want: Verdict,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Arrives {
    change: RulesChange,
    signed: bool,
}

fn shared() -> Shared {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../../misty-server/internal/permit/testdata/cases.json"
    );
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_json::from_str(&text).expect("the shared cases")
}

#[test]
fn the_shared_cases_hold() {
    let mut wrong = Vec::new();
    for case in shared().cases {
        let rules = match &case.arrives {
            Some(arrives) => accept(&case.rules, &arrives.change, arrives.signed),
            None => case.rules,
        };
        let got = decide(&case.permit, case.facts.as_ref(), &rules, &case.call);
        if got != case.want {
            wrong.push(format!(
                "{} {}: got {got:?}, want {:?}",
                case.n, case.name, case.want
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_run_gets_what_the_one_above_it_has_at_most() {
    for case in shared().narrow {
        assert_eq!(narrow(&case.above, case.asked), case.want, "{}", case.name);
    }
}

#[test]
fn both_sides_know_the_same_rights() {
    let listed: BTreeMap<_, _> = shared()
        .rights
        .into_iter()
        .flat_map(|(group, names)| names.into_iter().map(move |name| (name, group)))
        .collect();
    let known: BTreeMap<_, _> = RIGHTS
        .iter()
        .map(|(name, group)| ((*name).to_owned(), *group))
        .collect();
    assert_eq!(known, listed);
}
