use std::collections::BTreeSet;
use std::path::Path;

use reqwest::Method;
use serde_json::{json, Map, Value};

use super::ask;
use crate::tools::catalog::FixedLimit;
use crate::tools::more::space::request;
use crate::tools::{catalog, input_schema, ActionId, ActionSpec, SpaceStep};

fn steps() -> Vec<(SpaceStep, &'static ActionSpec)> {
    let steps = catalog().iter().filter_map(|spec| match spec.id {
        ActionId::SpaceStep(step) => Some((step, spec)),
        _ => None,
    });
    steps.collect()
}

/// Every way a step can be asked for, as far as what is asked depends on it: with all of its fields, with only the ones
/// it needs, with one of them more, and with each value of `op`.
fn ways(spec: &ActionSpec) -> Vec<Value> {
    let value = |field: &str| match field {
        "all" => json!(true),
        "op" => json!("follow"),
        _ => json!(format!("{field}-value")),
    };
    let with = |fields: &[&str]| -> Map<String, Value> {
        let pairs = fields
            .iter()
            .map(|field| ((*field).to_owned(), value(field)));
        pairs.collect()
    };
    let needed = with(spec.required_fields);
    let mut ways = vec![needed.clone(), with(spec.allowed_fields)];
    for field in spec.allowed_fields {
        let mut one_more = needed.clone();
        one_more.insert((*field).to_owned(), value(field));
        ways.push(one_more);
    }
    let schema = input_schema(spec);
    for op in schema["properties"]["op"]["enum"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let mut other = needed.clone();
        other.insert("op".into(), op.clone());
        ways.push(other);
    }
    if spec.allowed_fields.contains(&"channelId") {
        let mut general = needed;
        general.insert("channelId".into(), json!("general"));
        ways.push(general);
    }
    ways.into_iter().map(Value::Object).collect()
}

fn path_fields(path: &str) -> Vec<&str> {
    path.split('/')
        .filter_map(|part| part.strip_prefix('{')?.split('}').next())
        .collect()
}

#[test]
fn a_request_uses_only_what_its_step_takes() {
    assert!(steps().len() >= 100);
    for (step, spec) in steps() {
        for args in ways(spec) {
            let request = request(step, &args);
            let fields = request.query.iter().chain(request.body);
            for field in fields
                .map(|(field, _)| *field)
                .chain(path_fields(request.path))
            {
                let name = spec.full_name();
                assert!(spec.allowed_fields.contains(&field), "{name}: {field}");
            }
            assert!(request.method != Method::GET || request.body.is_empty());
        }
    }
}

/// A part of the path that is empty would be another path.
#[test]
fn what_a_path_needs_is_there() {
    for (step, spec) in steps() {
        for args in ways(spec) {
            for field in path_fields(request(step, &args).path) {
                let missing = args.get(field).is_none();
                // Without a word on what to clear, the server finds nothing to clear.
                let fine = step == SpaceStep::InboxArchive && field == "itemId";
                assert!(!missing || fine, "{} lacks {field}", spec.full_name());
            }
        }
    }
}

/// The server refuses whatever isn't in its list of what a run's pass opens.
#[test]
fn the_server_opens_every_request_to_its_step() {
    let list = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../../misty-server/internal/platform/httpapi/run_routes.go");
    let list = std::fs::read_to_string(list).expect("the server's list of routes");
    let shape = |path: &str| -> String {
        let path = path.split('?').next().unwrap_or_default();
        let parts = path
            .split('/')
            .map(|part| if part.starts_with('{') { "{}" } else { part });
        parts.collect::<Vec<_>>().join("/")
    };
    // Each route with the tool named last before it.
    let mut open = BTreeSet::new();
    let mut tool = "";
    for piece in list.split('"') {
        match piece.split_once(' ') {
            Some((method, path)) if path.starts_with('/') => {
                open.insert(format!("{tool} {method} {}", shape(path)));
            }
            None if piece.contains('.') && !piece.contains(['/', '\n']) => tool = piece,
            _ => {}
        }
    }
    for (step, spec) in steps() {
        for args in ways(spec) {
            let request = request(step, &args);
            let (name, method) = (spec.full_name(), &request.method);
            let asked = format!("{name} {method} {}", shape(request.path));
            assert!(open.contains(&asked), "{asked}");
        }
    }
}

#[test]
fn a_path_takes_nothing_as_it_is() {
    for bad in ["..", ".", "../../me/bots", "a/b", "a?x=1", "a#b", "a b"] {
        for (step, spec) in steps() {
            let mut args = Map::new();
            for field in spec.allowed_fields {
                args.insert((*field).to_owned(), json!(bad));
            }
            let args = Value::Object(args);
            let parts = request(step, &args).path.split('?').next().unwrap();
            let sent = ask(step, &args).path;
            let whole = reqwest::Url::parse(&format!("https://misty.test{sent}")).unwrap();
            let name = spec.full_name();
            assert_eq!(whole.fragment(), None, "{name}: {sent}");
            let got: Vec<_> = whole.path().split('/').collect();
            let wanted: Vec<_> = parts.split('/').collect();
            assert_eq!(got.len(), wanted.len(), "{name}: {sent}");
            for (got, wanted) in got.iter().zip(wanted) {
                assert!(wanted.starts_with('{') || *got == wanted, "{name}: {sent}");
            }
        }
    }
}

#[test]
fn only_what_looks_is_a_get_and_says_nothing_to_others() {
    for (step, spec) in steps() {
        let looks = spec.safety == crate::tools::ActionSafety::Read;
        assert!(!looks || spec.fixed_limit == FixedLimit::None);
        for args in ways(spec) {
            let get = request(step, &args).method == Method::GET;
            assert_eq!(get, looks, "{}", spec.full_name());
        }
    }
}

#[test]
fn the_general_chat_has_no_id_and_words_are_sent_as_a_message() {
    let general = json!({ "spaceId": "s", "channelId": "general" });
    assert_eq!(ask(SpaceStep::PinsList, &general).path, "/spaces/s/pins");
    assert_eq!(
        ask(SpaceStep::ThreadsList, &general).path,
        "/spaces/s/threads?scope=channel"
    );
    let closed = json!({ "spaceId": "s", "channelId": "c", "includeClosed": true });
    assert_eq!(
        ask(SpaceStep::ThreadsList, &closed).path,
        "/spaces/s/threads?scope=channel&conversation_id=c&include_closed=true"
    );
    let poll = json!({
        "spaceId": "s", "channelId": "General", "question": "Lunch?", "options": ["Yes", "No"],
    });
    assert_eq!(
        ask(SpaceStep::PollCreate, &poll).body,
        Some(json!({ "conversation_id": "", "question": "Lunch?", "options": ["Yes", "No"] }))
    );
    let later = json!({ "scheduledId": "m", "text": " Hi ", "sendAt": null });
    let later = ask(SpaceStep::ScheduledUpdate, &later);
    assert_eq!(later.path, "/me/scheduled-messages/m");
    assert_eq!(
        later.body,
        Some(json!({ "content": [{ "type": "text", "text": "Hi" }] }))
    );
}

#[test]
fn what_is_changed_in_parts_names_them() {
    let away = ask(
        SpaceStep::StatusSet,
        &json!({ "text": "Away", "until": "" }),
    );
    assert_eq!(
        away.path,
        "/me/status?fields=custom_expires_at%2Ccustom_text"
    );
    assert_eq!(
        away.body,
        Some(json!({ "custom_text": "Away", "custom_expires_at": null }))
    );
    // Nothing named would mean everything.
    let nothing = ask(SpaceStep::StatusSet, &json!({}));
    assert_eq!(nothing.path, "/me/status?fields=none");

    let muted = json!({ "spaceId": "s", "channelId": "c", "muted": true, "level": "mentions" });
    let muted = ask(SpaceStep::NotificationsSet, &muted);
    assert_eq!(muted.path, "/me/notification-prefs?fields=overrides");
    assert_eq!(
        muted.body,
        Some(
            json!({ "overrides": { "channel:s/c": { "level": "mentions", "muted_forever": true } } })
        )
    );
    let general = json!({ "spaceId": "s", "channelId": "general", "level": "off" });
    let general = ask(SpaceStep::NotificationsSet, &general).body.unwrap();
    assert!(general["overrides"]["channel:s/everyone"].is_object());
}
