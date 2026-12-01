use super::*;

const SITE: &str = "https://meet.example";

fn remembered(choices: &[(&str, &str, Option<bool>)]) -> Map<String, Value> {
    let mut all = Map::new();
    for (origin, kind, allow) in choices {
        apply_choice(&mut all, origin, &[*kind], *allow);
    }
    all
}

#[test]
fn a_site_is_asked_until_every_kind_it_wants_is_answered() {
    assert_eq!(decision(&Map::new(), SITE, &[CAMERA]), None);
    let all = remembered(&[(SITE, CAMERA, Some(true))]);
    assert_eq!(decision(&all, SITE, &[CAMERA]), Some(true));
    assert_eq!(decision(&all, SITE, &[CAMERA, MICROPHONE]), None);
    assert_eq!(decision(&all, "https://other.example", &[CAMERA]), None);
}

#[test]
fn one_refused_kind_refuses_the_whole_ask() {
    let all = remembered(&[(SITE, CAMERA, Some(true)), (SITE, MICROPHONE, Some(false))]);
    assert_eq!(decision(&all, SITE, &[CAMERA, MICROPHONE]), Some(false));
    assert_eq!(decision(&all, SITE, &[LOCATION, MICROPHONE]), Some(false));
    assert_eq!(decision(&all, SITE, &[]), Some(true));
}

#[test]
fn forgetting_every_choice_forgets_the_site() {
    let mut all = remembered(&[(SITE, CAMERA, Some(true)), (SITE, LOCATION, Some(true))]);
    apply_choice(&mut all, SITE, &[CAMERA], None);
    assert_eq!(all[SITE], json!({ "location": true }));
    apply_choice(&mut all, SITE, &[LOCATION], None);
    assert!(all.is_empty());
    apply_choice(&mut all, SITE, &[CAMERA], None);
    assert!(all.is_empty());
}

#[test]
fn a_changed_answer_replaces_the_old_one() {
    let mut all = remembered(&[(SITE, CAMERA, Some(false))]);
    apply_choice(&mut all, SITE, &[CAMERA], Some(true));
    assert_eq!(decision(&all, SITE, &[CAMERA]), Some(true));
}

#[test]
fn a_damaged_entry_is_left_alone_and_never_decides() {
    let mut all = Map::new();
    all.insert(SITE.to_owned(), json!("yes"));
    apply_choice(&mut all, SITE, &[CAMERA], Some(true));
    assert_eq!(all[SITE], json!("yes"));
    assert_eq!(decision(&all, SITE, &[CAMERA]), None);
    all.insert(SITE.to_owned(), json!({ "camera": "true" }));
    assert_eq!(decision(&all, SITE, &[CAMERA]), None);
}

#[test]
fn only_web_sites_have_an_origin() {
    assert_eq!(
        web_origin("https://Meet.Example:443/room?x=1").unwrap(),
        "https://meet.example"
    );
    assert_eq!(
        web_origin("http://localhost:3000/a").unwrap(),
        "http://localhost:3000"
    );
    for refused in [
        "file:///etc/hosts",
        "data:text/html,hi",
        "not a url",
        "about:blank",
    ] {
        assert_eq!(web_origin(refused).unwrap_err(), "That isn't a website.");
    }
}

#[test]
fn choices_are_kept_on_this_device() {
    let directory = tempfile::tempdir().unwrap();
    let store = database::store::Store::at(directory.path().join("misty.db"));
    assert!(read_document(&store).is_empty());
    let all = remembered(&[(SITE, CAMERA, Some(true)), (SITE, MICROPHONE, Some(true))]);
    write_document(&store, &all).unwrap();
    assert_eq!(read_document(&store), all);
    write_document(&store, &Map::new()).unwrap();
    assert!(read_document(&store).is_empty());
    let revision: i64 = store
        .connect()
        .unwrap()
        .query_row(
            "SELECT revision FROM settings_state WHERE scope = ?1",
            [SCOPE],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(revision, 2);
}

#[test]
fn an_unreadable_document_reads_as_nothing_remembered() {
    let directory = tempfile::tempdir().unwrap();
    let store = database::store::Store::at(directory.path().join("misty.db"));
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO settings_state(scope, revision, document) VALUES(?1, 1, '[1]')",
            [SCOPE],
        )
        .unwrap();
    assert!(read_document(&store).is_empty());
}
