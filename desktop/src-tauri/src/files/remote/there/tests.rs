use serde_json::json;

use super::{
    ask::{merge, pieces, sentence, Computer},
    between::paired,
    for_agents::which,
};
use crate::server_api::Refused;

fn refused(code: &str, message: &str) -> Refused {
    Refused {
        code: code.into(),
        message: message.into(),
    }
}

#[test]
fn each_code_has_its_sentence_with_the_computers_name() {
    for (code, wanted) in [
        ("asleep", "Studio Mac is asleep or offline."),
        ("gone", "Studio Mac is asleep or offline."),
        (
            "off",
            "Remote control is off on Studio Mac. Turn it on in its Settings.",
        ),
        ("app_closed", "Open Misty on Studio Mac."),
        (
            "files_off",
            "Files is off on Studio Mac. Turn it on in its Settings, under Files.",
        ),
        (
            "device_waiting",
            "Say yes on Studio Mac to open its files here.",
        ),
        (
            "device_refused",
            "Studio Mac doesn't let this device open its files. You can change that in its \
Settings, under Files.",
        ),
        (
            "two_factor_required",
            "Turn on two-factor authentication to reach your other computers' files.",
        ),
        ("timeout", "Studio Mac didn't answer."),
        (
            "too_large",
            "That is too much for Studio Mac to send at once.",
        ),
        (
            "lost",
            "Studio Mac stopped answering. Look there whether it was done before you try again.",
        ),
        ("changed", "a.txt: No such file."),
        ("failed", "a.txt: No such file."),
        ("agent_not_allowed", "a.txt: No such file."),
        ("something_new", "Studio Mac couldn't do that. Try again."),
    ] {
        let message = "a.txt: No such file.";
        assert_eq!(sentence(&refused(code, message), "Studio Mac"), wanted);
    }
    assert_eq!(
        sentence(&refused("asleep", ""), "that computer"),
        "That computer is asleep or offline."
    );
}

#[test]
fn a_long_list_goes_in_pieces_that_each_fit() {
    let paths: Vec<String> = (0..400)
        .map(|number| format!("/Users/ana/Documents/Some folder/A file called {number}.txt"))
        .collect();
    let args = json!({ "paths": paths, "into": "/Users/ana", "move": false, "conflict": "skip" });
    let all = pieces("files.transfer", args).unwrap();
    assert!(all.len() > 1);
    let mut sent = Vec::new();
    for piece in &all {
        assert!(piece.to_string().len() < 12 * 1024);
        assert_eq!(piece["into"], "/Users/ana");
        sent.extend(piece["paths"].as_array().unwrap().iter().cloned());
    }
    assert_eq!(json!(sent), json!(paths));

    let short = json!({ "paths": ["/a"] });
    assert_eq!(pieces("files.trash", short.clone()).unwrap(), [short]);
    let long = "x".repeat(13_000);
    assert!(pieces("files.trash", json!({ "paths": [long] })).is_none());
    assert!(pieces("files.list", json!({ "path": long })).is_none());
}

#[test]
fn the_answers_to_the_pieces_become_one() {
    let mut all = serde_json::Value::Null;
    merge(&mut all, json!([1]));
    merge(&mut all, json!([2, 3]));
    assert_eq!(all, json!([1, 2, 3]));
    let mut all = json!({ "created": ["a"], "failed": [], "cancelled": false });
    let more = json!({ "created": ["b"], "failed": [{ "path": "c" }], "cancelled": false });
    merge(&mut all, more);
    assert_eq!(all["created"], json!(["a", "b"]));
    assert_eq!(all["failed"].as_array().unwrap().len(), 1);
}

#[test]
fn copies_are_matched_with_their_originals() {
    let text = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
    let both = paired(&text(&["/a/x", "/a/y"]), &text(&["/b/x", "/b/y 2"]));
    assert_eq!(both[1], ("/a/y".to_owned(), "/b/y 2".to_owned()));
    let some = paired(&text(&["/a/x", "/a/y"]), &text(&["/b/y"]));
    assert_eq!(some, [("/a/y".to_owned(), "/b/y".to_owned())]);
}

#[test]
fn a_tool_names_a_computer_by_name_or_id_and_never_gets_another() {
    let computer = |id: &str, name: &str| Computer {
        id: id.into(),
        name: name.into(),
        platform: "macos".into(),
        online: true,
        remote_control: true,
    };
    let list = [
        computer("dev_1", "Studio Mac"),
        computer("dev_2", "Twin"),
        computer("dev_3", "Twin"),
        computer("dev_4", "This one"),
    ];
    let own = ("dev_4".to_owned(), "This one".to_owned());
    let find = |text: &str| which(&list, Some(&own), text).map(|found| found.map(|one| one.id));
    assert_eq!(find("studio mac"), Ok(Some("dev_1".into())));
    assert_eq!(find("dev_3"), Ok(Some("dev_3".into())));
    for here in ["this", "dev_4", "This one"] {
        assert_eq!(find(here), Ok(None), "{here}");
    }
    assert!(find("Twin").unwrap_err().contains("More than one"));
    assert!(find("Studio").unwrap_err().contains("no computer"));
}
