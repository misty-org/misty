use std::sync::{Arc, Mutex};

use super::*;

fn store() -> (tempfile::TempDir, Store) {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::at(directory.path().join("misty.db"));
    (directory, store)
}

fn mounted(mount: &str, app: &str) -> String {
    frames::register(mount, app, "1.0.0", "window-1").unwrap();
    key_of(mount).unwrap()
}

fn answered() -> (Arc<Mutex<Option<bool>>>, Answer) {
    let seen = Arc::new(Mutex::new(None));
    let keep = seen.clone();
    (
        seen,
        Box::new(move |allow| {
            *keep.lock().unwrap() = Some(allow);
        }),
    )
}

fn question_id(body: &str) -> String {
    serde_json::from_str::<Value>(body).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_page_that_is_not_mounted_is_refused_without_asking() {
    let (_directory, store) = store();
    let (seen, answer) = answered();

    assert!(hold(&store, "perm-nowhere", vec![CAMERA], answer).is_none());
    assert_eq!(*seen.lock().unwrap(), Some(false));
}

#[test]
fn the_first_request_asks_the_person_and_their_answer_is_kept() {
    let (_directory, store) = store();
    let key = mounted("perm-first", "whiteboard");
    let (seen, answer) = answered();

    let body = hold(&store, "perm-first", vec![CAMERA, MICROPHONE], answer).unwrap();
    let asked: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(asked["kinds"], json!(["camera", "microphone"]));
    assert_eq!(*seen.lock().unwrap(), None);

    settle(&store, "perm-first", &question_id(&body), true).unwrap();
    assert_eq!(*seen.lock().unwrap(), Some(true));
    assert_eq!(decided(&store, &key, &[CAMERA, MICROPHONE]), Some(true));
    assert_eq!(decided(&store, &key, &[LOCATION]), None);
}

#[test]
fn a_site_is_asked_only_once_for_what_it_was_already_given() {
    let (_directory, store) = store();
    let key = mounted("perm-once", "recorder");
    remember(&store, &key, &[MICROPHONE], true);
    let (seen, answer) = answered();

    assert!(hold(&store, "perm-once", vec![MICROPHONE], answer).is_none());
    assert_eq!(*seen.lock().unwrap(), Some(true));

    let (seen, answer) = answered();
    assert!(hold(&store, "perm-once", vec![MICROPHONE, CAMERA], answer).is_some());
    assert_eq!(*seen.lock().unwrap(), None);
}

#[test]
fn a_refusal_is_kept_and_answers_every_later_request_that_includes_it() {
    let (_directory, store) = store();
    let key = mounted("perm-refused", "maps");
    let (_, answer) = answered();
    let body = hold(&store, "perm-refused", vec![LOCATION], answer).unwrap();
    settle(&store, "perm-refused", &question_id(&body), false).unwrap();

    let (seen, answer) = answered();
    assert!(hold(&store, "perm-refused", vec![CAMERA, LOCATION], answer).is_none());
    assert_eq!(*seen.lock().unwrap(), Some(false));
    assert_eq!(decided(&store, &key, &[LOCATION]), Some(false));
}

#[test]
fn choices_belong_to_one_app_and_never_carry_to_another() {
    let (_directory, store) = store();
    let first = mounted("perm-app-a", "camera-app");
    let second = mounted("perm-app-b", "other-app");
    remember(&store, &first, &[CAMERA], true);

    assert_ne!(first, second);
    assert_eq!(decided(&store, &second, &[CAMERA]), None);
}

#[test]
fn an_answer_from_another_page_or_a_second_answer_is_refused() {
    let (_directory, store) = store();
    mounted("perm-answer", "notes");
    let (seen, answer) = answered();
    let id = question_id(&hold(&store, "perm-answer", vec![CAMERA], answer).unwrap());

    assert_eq!(
        settle(&store, "perm-elsewhere", &id, true),
        Err("That question was already answered.".to_owned())
    );
    assert_eq!(*seen.lock().unwrap(), None);
    assert!(settle(&store, "perm-answer", "never-asked", true).is_err());
    assert_eq!(*seen.lock().unwrap(), None);
}

#[test]
fn closing_a_page_refuses_whatever_it_was_still_waiting_on() {
    let (_directory, store) = store();
    mounted("perm-closing", "sketch");
    mounted("perm-staying", "sketch-two");
    let (closing, answer) = answered();
    let id = question_id(&hold(&store, "perm-closing", vec![CAMERA], answer).unwrap());
    let (staying, answer) = answered();
    hold(&store, "perm-staying", vec![CAMERA], answer).unwrap();

    forget_mount("perm-closing");

    assert_eq!(*closing.lock().unwrap(), Some(false));
    assert_eq!(*staying.lock().unwrap(), None);
    assert!(settle(&store, "perm-closing", &id, true).is_err());
    forget_mount("perm-staying");
    assert_eq!(*staying.lock().unwrap(), Some(false));
}

#[test]
fn forgetting_every_choice_asks_again() {
    let (_directory, store) = store();
    let key = mounted("perm-forget", "voice-notes");
    remember(&store, &key, &[MICROPHONE], true);

    write_all(&store, &Map::new()).unwrap();

    assert_eq!(decided(&store, &key, &[MICROPHONE]), None);
}

#[test]
fn a_damaged_record_reads_as_nothing_decided() {
    let (_directory, store) = store();
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO settings_state(scope, revision, document) VALUES(?1, 1, 'not json')",
            [SCOPE],
        )
        .unwrap();

    assert!(read_all(&store).is_empty());
    remember(&store, "app", &[CAMERA], true);
    assert_eq!(decided(&store, "app", &[CAMERA]), Some(true));
}
