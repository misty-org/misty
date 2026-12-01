use sources::SourceKind;

use super::*;

fn opened() -> &'static Sources {
    let dir = tempfile::Builder::new()
        .prefix("misty-remote-data-")
        .tempdir()
        .unwrap()
        .keep();
    Sources::open(&dir).unwrap()
}

fn computer_place(device: &str, root: &str) -> Source {
    opened()
        .add(
            SourceKind::Computer,
            "Desk",
            Origin::Computer {
                device: device.into(),
                device_name: "Desk".into(),
                source: format!("src_{device}"),
                root: root.into(),
            },
            false,
        )
        .unwrap()
}

#[test]
fn only_addresses_of_other_places_are_remote() {
    assert!(is_remote("s3://bucket/a.txt"));
    assert!(is_remote("computer://Laptop/a.txt"));
    assert!(!is_remote("file:///Users/me/a.txt"));
    assert!(!is_remote("/Users/me/a.txt"));
}

#[test]
fn an_address_resolves_to_the_longest_place_holding_it() {
    let wide = computer_place("remote-wide", "Work");
    let narrow = computer_place("remote-narrow", "Work/Deep");
    let base = wide.uri();

    let (found, rest) = resolve(&format!("{base}/plan.txt")).unwrap();
    assert_eq!(found.id, wide.id);
    assert_eq!(rest, "plan.txt");

    let (found, rest) = resolve(&format!("{}/", narrow.uri())).unwrap();
    assert_eq!(found.id, narrow.id);
    assert_eq!(rest, "");

    assert_eq!(
        resolve(&format!("{base}/../secret")).unwrap_err(),
        "Agents name paths without \"..\"."
    );
    assert_eq!(
        resolve("computer://Nowhere/at/all").unwrap_err(),
        "That address isn't a place Misty reaches. Add it in Files first."
    );
}

#[test]
fn bytes_show_as_text_unless_they_are_binary() {
    assert_eq!(shown(b"hello"), ("hello".to_owned(), "utf8"));
    assert_eq!(shown(b"a\0b"), ("YQBi".to_owned(), "base64"));
    assert_eq!(shown(&[0xff, 0xfe]), ("//4=".to_owned(), "base64"));
}

#[test]
fn only_an_agent_reaches_other_places() {
    assert_eq!(
        call("files.list", &json!({ "path": "computer://Desk/a" })).unwrap_err(),
        "Only an agent's tools reach this."
    );
}
