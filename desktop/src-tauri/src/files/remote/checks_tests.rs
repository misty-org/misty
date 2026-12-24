//! The checks before any file is touched, in their order, and the one question among them.
use std::{
    sync::{mpsc, Mutex, MutexGuard},
    time::Duration,
};

use serde_json::{json, Value};
use storage::store::Store;

use super::{
    devices::{self, Answer, Membership, Question},
    remote_files, Desk, Refusal,
};
use crate::files::files_gate;

pub(super) const ACCOUNT: &str = "acc-1";
pub(super) const DEVICE: &str = "dev-phone";
pub(super) const KEY: &str = "key-1";

pub(super) struct TestDesk {
    _dir: tempfile::TempDir,
    pub(super) store: Store,
    membership: Mutex<Membership>,
    asked: Mutex<Vec<Question>>,
}

impl TestDesk {
    pub(super) fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("misty-desk-")
            .tempdir()
            .unwrap();
        Self {
            store: Store::at(dir.path().join("misty.db")),
            _dir: dir,
            membership: Mutex::new(Membership::Member("iPhone".into())),
            asked: Mutex::default(),
        }
    }

    pub(super) fn answer(&self, jkt: &str, allowed: bool) {
        let answer = Answer {
            jkt: jkt.into(),
            name: "iPhone".into(),
            allowed,
            at: 1,
        };
        devices::keep(&self.store, ACCOUNT, DEVICE, &answer).unwrap();
    }

    pub(super) fn call(&self, op: &str, args: Value) -> Result<Value, Refusal> {
        remote_files(self, op, args, DEVICE, KEY)
    }

    fn code(&self, op: &str, args: Value) -> &'static str {
        self.call(op, args).unwrap_err().code
    }

    fn asked(&self) -> Vec<Question> {
        self.asked.lock().unwrap().clone()
    }
}

impl Desk for TestDesk {
    fn store(&self) -> Option<Store> {
        Some(self.store.clone())
    }

    fn account(&self) -> Option<String> {
        Some(ACCOUNT.into())
    }

    fn membership(&self, _device: &str) -> Membership {
        self.membership.lock().unwrap().clone()
    }

    fn ask(&self, question: Question) {
        self.asked.lock().unwrap().push(question);
    }
}

/// Files on for one test at a time, and off again after it.
pub(super) struct FilesOn {
    _turn: MutexGuard<'static, ()>,
}

impl FilesOn {
    pub(super) fn new() -> Self {
        let turn = files_gate::turn();
        ::files::disk::allow_files();
        Self { _turn: turn }
    }
}

impl Drop for FilesOn {
    fn drop(&mut self) {
        ::files::disk::revoke_files();
    }
}

#[test]
fn another_device_may_ask_for_exactly_what_the_contract_lists() {
    let mut names: Vec<&str> = ::files::ops::listed()
        .into_iter()
        .filter(|op| op.callers.peer)
        .map(|op| op.name)
        .collect();
    names.retain(|name| !name.starts_with("test."));
    names.dedup();
    assert_eq!(
        names,
        [
            "files.allow_agent",
            "files.arrange",
            "files.arrange_plan",
            "files.checksum",
            "files.compare",
            "files.compress",
            "files.conflicts",
            "files.create_folder",
            "files.duplicate",
            "files.duplicates",
            "files.extract",
            "files.find",
            "files.folder_size",
            "files.forget_agent",
            "files.free_space",
            "files.head_inside",
            "files.hello",
            "files.info",
            "files.job_stop",
            "files.jobs",
            "files.list",
            "files.look_inside",
            "files.marks",
            "files.media",
            "files.put_back",
            "files.put_back_doubts",
            "files.read_head",
            "files.receive",
            "files.rename",
            "files.rename_many",
            "files.rename_preview",
            "files.send",
            "files.size_tree",
            "files.thumbnail",
            "files.transfer",
            "files.trash",
            "files.trashed",
            "files.version_restore",
            "files.versions",
            "files.work_stop",
        ]
    );
    for op in ::files::ops::listed() {
        assert!(
            !(op.callers.peer && op.callers.agent),
            "{}: an agent here and another device go through different checks",
            op.name
        );
    }
}

#[test]
fn each_check_comes_before_the_next() {
    let turn = files_gate::turn();
    let desk = TestDesk::new();
    // Every later check would refuse these too.
    let args = || json!({ "path": "/no/such/place", "agent": "scout" });
    for op in [
        "files.delete_now",
        "files.delete_trashed",
        "files.star",
        "terminal.open",
        "",
    ] {
        assert_eq!(desk.code(op, args()), "op_not_allowed", "{op}");
    }
    assert_eq!(desk.code("files.list", args()), "files_off");
    assert!(desk.asked().is_empty());
    drop(turn);

    let _on = FilesOn::new();
    let find = json!({ "query": "notes", "limit": 5 });
    assert_eq!(desk.code("files.find", find), "device_waiting");
    assert!(desk.asked().is_empty(), "a search never shows the question");
    assert_eq!(desk.code("files.list", args()), "device_waiting");
    assert_eq!(
        desk.asked(),
        [Question {
            account: ACCOUNT.into(),
            device: DEVICE.into(),
            jkt: KEY.into(),
            name: "iPhone".into(),
        }]
    );
    desk.answer(KEY, false);
    assert_eq!(desk.code("files.list", args()), "device_refused");
    assert_eq!(desk.asked().len(), 1, "a no isn't asked about again");
    desk.answer(KEY, true);
    assert_eq!(desk.code("files.list", args()), "agent_not_allowed");
    assert_eq!(
        desk.code("files.list", json!({ "path": "/no/such/place" })),
        "failed"
    );
    // The places that are closed to everyone stay so.
    let keys = dirs::home_dir().unwrap().join(".misty");
    let closed = desk.call("files.list", json!({ "path": keys }));
    assert_eq!(closed.unwrap_err().code, "failed");
    desk.call("files.hello", json!({})).unwrap();
}

#[test]
fn a_changed_key_asks_again_and_a_removed_device_loses_its_yes() {
    let _on = FilesOn::new();
    let desk = TestDesk::new();
    desk.answer(KEY, true);
    desk.call("files.hello", json!({})).unwrap();

    let other = remote_files(&desk, "files.hello", json!({}), DEVICE, "key-2");
    assert_eq!(other.unwrap_err().code, "device_waiting");
    assert_eq!(desk.asked()[0].jkt, "key-2");
    desk.answer("key-2", true);
    assert_eq!(desk.code("files.hello", json!({})), "device_waiting");

    desk.answer(KEY, true);
    *desk.membership.lock().unwrap() = Membership::Unknown;
    desk.call("files.hello", json!({})).unwrap();
    *desk.membership.lock().unwrap() = Membership::Removed;
    assert_eq!(desk.code("files.hello", json!({})), "device_refused");
    assert!(devices::kept(&desk.store, ACCOUNT, DEVICE)
        .unwrap()
        .is_none());
    *desk.membership.lock().unwrap() = Membership::Member("iPhone".into());
    assert_eq!(desk.code("files.hello", json!({})), "device_waiting");
}

#[test]
fn a_device_without_a_name_or_key_that_could_be_kept_is_refused() {
    let _on = FilesOn::new();
    let desk = TestDesk::new();
    for (device, key) in [
        ("", KEY),
        (DEVICE, ""),
        ("dev:other", KEY),
        ("dev phone", KEY),
        (&"d".repeat(129) as &str, KEY),
    ] {
        let refused = remote_files(&desk, "files.hello", json!({}), device, key);
        assert_eq!(refused.unwrap_err().code, "device_refused", "{device}");
    }
    assert!(desk.asked().is_empty());
}

#[test]
fn the_name_in_the_question_is_plain_words() {
    let _on = FilesOn::new();
    let desk = TestDesk::new();
    let shown = |name: &str| {
        *desk.membership.lock().unwrap() = Membership::Member(name.into());
        desk.code("files.hello", json!({}));
        desk.asked().pop().unwrap().name
    };
    assert_eq!(shown(" My\nphone\u{202e} "), "Myphone");
    assert_eq!(shown("\u{200b}\n"), "another device");
    assert_eq!(shown(&"x".repeat(500)).len(), 64);
}

fn question(device: &str) -> Question {
    Question {
        account: ACCOUNT.into(),
        device: device.into(),
        jkt: KEY.into(),
        name: device.into(),
    }
}

#[test]
fn one_question_is_open_at_a_time_and_only_an_answer_is_kept() {
    let _turn = files_gate::turn();
    let desk = TestDesk::new();
    let wait = Duration::from_secs(10);
    for (said, kept) in [
        (Some(true), Some(true)),
        (Some(false), Some(false)),
        (None, None),
    ] {
        devices::forget(&desk.store, ACCOUNT, "first").unwrap();
        let (shown, is_shown) = mpsc::channel();
        let (answer, answered) = mpsc::channel();
        let (done, is_done) = mpsc::channel();
        assert!(devices::ask_with(
            desk.store.clone(),
            question("first"),
            move |_| {
                shown.send(()).unwrap();
                answered.recv_timeout(wait).unwrap()
            },
            move |_| done.send(()).unwrap(),
        ));
        is_shown.recv_timeout(wait).unwrap();
        for device in ["first", "second"] {
            let asked = devices::ask_with(
                desk.store.clone(),
                question(device),
                |_| panic!("a second question opened"),
                |_| {},
            );
            assert!(!asked);
        }
        assert!(
            devices::kept(&desk.store, ACCOUNT, "first")
                .unwrap()
                .is_none(),
            "nothing is allowed while it is open"
        );
        answer.send(said).unwrap();
        is_done.recv_timeout(wait).unwrap();
        let now = devices::kept(&desk.store, ACCOUNT, "first").unwrap();
        assert_eq!(now.map(|answer| answer.allowed), kept);
        assert!(devices::kept(&desk.store, ACCOUNT, "second")
            .unwrap()
            .is_none());
    }
}

#[test]
fn answers_are_listed_changed_and_forgotten() {
    let desk = TestDesk::new();
    let answer = |name: &str, allowed| Answer {
        jkt: KEY.into(),
        name: name.into(),
        allowed,
        at: 5,
    };
    devices::keep(&desk.store, ACCOUNT, "b", &answer("Studio", true)).unwrap();
    devices::keep(&desk.store, ACCOUNT, "a", &answer("iPhone", false)).unwrap();
    devices::keep(&desk.store, "acc-2", "c", &answer("Theirs", true)).unwrap();

    let members = [("b".to_owned(), "Studio Mac".to_owned())];
    let listed = devices::listed(&desk.store, ACCOUNT, Some(&members)).unwrap();
    assert_eq!(
        serde_json::to_value(listed).unwrap(),
        json!([
            { "device": "a", "name": "iPhone", "allowed": false, "at": 5 },
            { "device": "b", "name": "Studio Mac", "allowed": true, "at": 5 },
        ])
    );

    devices::refuse(&desk.store, ACCOUNT, "b").unwrap();
    let now = devices::kept(&desk.store, ACCOUNT, "b").unwrap().unwrap();
    assert!(!now.allowed && now.jkt == KEY);
    devices::refuse(&desk.store, ACCOUNT, "nobody").unwrap();
    assert!(devices::kept(&desk.store, ACCOUNT, "nobody")
        .unwrap()
        .is_none());

    devices::forget_removed(&desk.store, ACCOUNT, &members);
    let left = devices::all(&desk.store, ACCOUNT).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0, "b");
    assert_eq!(devices::all(&desk.store, "acc-2").unwrap().len(), 1);
}

#[test]
fn a_page_can_neither_read_nor_write_an_answer() {
    let desk = TestDesk::new();
    desk.answer(KEY, false);
    let scope = format!("grant:device:{ACCOUNT}:{DEVICE}");
    let yes = json!({ "jkt": KEY, "name": "iPhone", "allowed": true, "at": 1 });
    use crate::settings::profile_store::profile_state;
    assert!(profile_state(&desk.store, &scope, Some((1, yes))).is_err());
    assert!(profile_state(&desk.store, &scope, None).is_err());
    assert!(
        !devices::kept(&desk.store, ACCOUNT, DEVICE)
            .unwrap()
            .unwrap()
            .allowed
    );
}
