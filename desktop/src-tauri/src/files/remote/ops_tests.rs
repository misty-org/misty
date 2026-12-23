//! Every operation as another device asks for it, in temporary folders.
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use ::files::Access;
use serde_json::{json, Value};

use super::{
    checks_tests::{FilesOn, TestDesk, KEY},
    stand_in::{StandIn, TRANSFER},
};

struct World {
    desk: TestDesk,
    _dir: tempfile::TempDir,
    root: PathBuf,
    _on: FilesOn,
}

impl World {
    fn new() -> Self {
        let on = FilesOn::new();
        let dir = tempfile::Builder::new()
            .prefix("misty-peer-")
            .tempdir()
            .unwrap();
        let desk = TestDesk::new();
        desk.answer(KEY, true);
        let root = std::fs::canonicalize(dir.path()).unwrap();
        Self {
            desk,
            _dir: dir,
            root,
            _on: on,
        }
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    fn ask(&self, op: &str, args: Value) -> Value {
        self.desk.call(op, args).unwrap()
    }

    fn refused(&self, op: &str, args: Value) -> (&'static str, String) {
        let refusal = self.desk.call(op, args).unwrap_err();
        (refusal.code, refusal.message)
    }

    fn finished(&self, job: &Value) -> Value {
        for _ in 0..1000 {
            let row = self.ask("files.jobs", json!({ "ids": [job] }))[0].clone();
            if !matches!(row["state"].as_str(), Some("queued" | "running" | "paused")) {
                return row;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the job never finished");
    }
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_computer_says_hello_with_its_places() {
    let world = World::new();
    let hello = world.ask("files.hello", json!({}));
    assert_eq!(hello["platform"], std::env::consts::OS);
    assert!(!hello["name"].as_str().unwrap().is_empty());
    let home = dirs::home_dir().unwrap();
    assert_eq!(hello["home"], json!(home));
    assert_eq!(hello["places"][0]["kind"], "home");
    assert_eq!(hello["places"][0]["path"], json!(home));
}

#[test]
fn a_folder_is_listed_described_and_read_within_the_limits() {
    let world = World::new();
    world.write("a.txt", "words");
    world.write(".secret", "");
    let big = world.write("big.txt", &"x".repeat(300 * 1024));
    let listing = world.ask("files.list", json!({ "path": world.root }));
    assert_eq!(listing["entries"].as_array().unwrap().len(), 2);
    assert_eq!(listing["truncated"], false);
    let listing = world.ask("files.list", json!({ "path": world.root, "hidden": true }));
    assert_eq!(listing["entries"].as_array().unwrap().len(), 3);

    let info = world.ask("files.info", json!({ "path": big }));
    assert!(info.to_string().contains("big.txt"));
    let head = world.ask(
        "files.read_head",
        json!({ "path": big, "limit": u64::from(u32::MAX) }),
    );
    let text = head.to_string().len();
    assert!((256 * 1024..258 * 1024).contains(&text), "{text}");
    let size = world.ask("files.folder_size", json!({ "path": world.root }));
    assert_eq!(size, json!({ "bytes": 300 * 1024 + 5, "items": 3 }));

    for path in ["relative", "../up", ""] {
        assert_eq!(
            world.refused("files.list", json!({ "path": path })).0,
            "failed"
        );
    }
}

#[test]
fn a_long_listing_is_cut_at_its_end() {
    let world = World::new();
    for name in ["c", "a", "b", "d"] {
        world.write(name, "");
    }
    let all = || crate::files::listing::list_folder(&world.root, false).unwrap();
    let (cut, truncated) = super::ops::cut(all(), 3, usize::MAX);
    assert!(truncated);
    let names: Vec<&str> = cut.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c"]);
    assert!(!super::ops::cut(all(), 4, usize::MAX).1);
    // An answer has a limit in bytes too, whatever the number of items.
    let one = serde_json::to_string(&all()[0]).unwrap().len();
    let (cut, truncated) = super::ops::cut(all(), 4, one * 2 + one / 2);
    assert!(truncated);
    assert_eq!(cut.len(), 2);
}

#[test]
fn a_thumbnail_gets_smaller_until_it_can_be_sent() {
    let made = super::ops::small_enough(1024, &|size| {
        Some((vec![0; size as usize * 200], "image/png"))
    });
    assert_eq!(made.unwrap().0.len(), 128 * 200);
    assert!(super::ops::small_enough(64, &|_| Some((vec![0; 1 << 20], "image/png"))).is_none());
    assert!(super::ops::small_enough(64, &|_| None).is_none());

    let world = World::new();
    let picture = world.root.join("dot.png");
    image::RgbImage::new(600, 400).save(&picture).unwrap();
    let made = world.ask("files.thumbnail", json!({ "path": picture, "size": 256 }));
    assert!(made["mime"].as_str().unwrap().starts_with("image/"));
    assert!(made["data"].as_str().unwrap().len() <= 64 * 1024);
    let words = world.write("a.unknown-kind", "words");
    let none = world
        .desk
        .call("files.thumbnail", json!({ "path": words, "size": 64 }));
    assert!(none.is_ok());
    let gone = json!({ "path": world.root.join("gone.png"), "size": 64 });
    assert_eq!(world.refused("files.thumbnail", gone).0, "failed");
}

#[test]
fn finding_says_how_far_the_index_is() {
    let world = World::new();
    let found = world.ask("files.find", json!({ "query": "plan", "limit": 10 }));
    assert!(found["items"].is_array());
    assert!(["off", "indexing", "ready"].contains(&found["state"].as_str().unwrap()));
}

#[test]
fn items_are_made_renamed_duplicated_and_trashed() {
    let world = World::new();
    let made = world.ask(
        "files.create_folder",
        json!({ "dir": world.root, "name": "plans" }),
    );
    assert!(made.to_string().contains("plans"));
    let file = world.write("plans/a.txt", "words");
    world.ask("files.rename", json!({ "path": file, "name": "b.txt" }));
    let file = world.root.join("plans/b.txt");
    let copies = world.ask("files.duplicate", json!({ "paths": [file] }));
    assert_eq!(copies["created"].as_array().unwrap().len(), 1);
    assert_eq!(names(&world.root.join("plans")).len(), 2);
    let clashes = world.ask(
        "files.conflicts",
        json!({ "sources": [file], "dir": world.root.join("plans") }),
    );
    assert!(clashes.is_array());

    assert_eq!(
        world
            .refused(
                "files.create_folder",
                json!({ "dir": world.root, "name": "../up" })
            )
            .0,
        "failed"
    );
    // Nothing of the system's own is touched, and nothing is deleted for good.
    let kept = world.ask("files.trash", json!({ "paths": ["/"] }));
    assert_eq!(kept["trashed"], json!([]));
    assert_eq!(kept["failed"][0]["path"], "/");
    let back = world.ask("files.put_back", json!({ "ids": ["no-such-id"] }));
    assert_eq!(back["created"], json!([]));
    assert_eq!(back["gone"], json!(["no-such-id"]));
}

#[test]
fn what_was_done_is_told_beside_what_failed() {
    let world = World::new();
    let file = world.write("plans/a.txt", "words");
    let none = world.root.join("plans/none.txt");
    let made = world.ask("files.duplicate", json!({ "paths": [none, file] }));
    assert_eq!(made["created"].as_array().unwrap().len(), 1);
    assert_eq!(made["failed"][0]["path"], json!(none));
    let done = world.ask("files.trash", json!({ "paths": [none, file] }));
    assert_eq!(done["trashed"][0]["originalPath"], json!(file));
    assert_eq!(done["failed"][0]["path"], json!(none));
    assert!(!file.exists());
    let back = world.ask(
        "files.put_back",
        json!({ "ids": [done["trashed"][0]["id"], "no-such-id"] }),
    );
    assert_eq!(back["back"], json!([done["trashed"][0]["id"]]));
    assert_eq!(back["gone"], json!(["no-such-id"]));
    assert!(file.exists());
}

#[test]
fn an_item_goes_to_the_trash_only_while_it_is_what_its_mark_says() {
    let world = World::new();
    let inner = world.write("plans/deep/a.txt", "words");
    let folder = world.root.join("plans");
    let mark = || {
        world.ask("files.marks", json!({ "paths": [folder] }))[0]["mark"]
            .as_str()
            .map(str::to_owned)
    };
    let before = mark().unwrap();
    assert_eq!(mark().as_ref(), Some(&before));
    // Something new, deep inside it.
    let added = world.write("plans/deep/b.txt", "newer");
    let trash =
        |mark: Option<&str>| world.ask("files.trash", json!({ "paths": [folder], "mark": mark }));
    for stale in [Some(before.as_str()), None] {
        let kept = trash(stale);
        assert_eq!(kept["trashed"], json!([]));
        assert_eq!(kept["failed"][0]["code"], "changed");
    }
    assert!(inner.exists() && added.exists());
    let gone = trash(mark().as_deref());
    assert_eq!(gone["trashed"].as_array().unwrap().len(), 1);
    assert!(!folder.exists());
    let none = world.ask("files.marks", json!({ "paths": [folder] }));
    assert_eq!(none[0]["mark"], json!(null));
}

#[test]
fn a_copy_and_a_move_run_as_jobs() {
    crate::background::start_for_tests();
    let world = World::new();
    let file = world.write("from/a.txt", "new");
    world.write("into/a.txt", "old");
    let into = world.root.join("into");
    let start = |moves: bool, conflict: &str| {
        let args = json!({ "paths": [file], "into": into, "move": moves, "conflict": conflict });
        world.finished(&world.ask("files.transfer", args)["jobs"][0])
    };
    let skipped = start(false, "skip");
    assert_eq!(skipped["state"], "completed");
    assert_eq!(names(&into), ["a.txt"]);
    let both = start(false, "keep_both");
    assert_eq!(both["created"].as_array().unwrap().len(), 1);
    assert_eq!(names(&into).len(), 2);
    assert_eq!(std::fs::read_to_string(into.join("a.txt")).unwrap(), "old");
    let moved = start(true, "keep_both");
    assert_eq!(moved["state"], "completed");
    assert!(!file.exists());
    // Skip would pass it over, since the name is taken.
    let gone = start(false, "keep_both");
    assert_eq!(gone["state"], "failed");
    assert!(!gone["error"].as_str().unwrap().is_empty());

    assert_eq!(
        world.ask("files.jobs", json!({ "ids": ["nonsense"] })),
        json!([])
    );
    assert_eq!(
        world.ask("files.job_stop", json!({ "ids": ["nonsense"] })),
        json!({})
    );
    let odd = json!({ "paths": [file], "into": into, "move": false, "conflict": "overwrite" });
    assert_eq!(world.refused("files.transfer", odd).0, "failed");
}

#[test]
fn a_file_goes_out_and_comes_in_as_jobs_that_can_be_stopped() {
    crate::background::start_for_tests();
    let world = World::new();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let file = world.write("from/a.txt", "words");
    let into = world.root.join("into");
    std::fs::create_dir_all(&into).unwrap();

    let stand_in = runtime.block_on(StandIn::start(&[]));
    stand_in.server("acc-ops");
    crate::server_api::account_changed(&stand_in.base, Some("acc-ops"));
    let item = world.ask("files.send", json!({ "transfer": TRANSFER, "path": file }));
    assert_eq!(item["name"], "a.txt");
    assert_eq!((&item["folder"], &item["size"]), (&json!(false), &json!(5)));
    let receive = |name: &str, size: u64| {
        json!({
            "transfer": TRANSFER, "into": into, "name": name, "folder": false, "size": size,
            "modified_ms": item["modified_ms"], "conflict": "skip",
        })
    };
    let done = world.finished(&world.ask("files.receive", receive("a.txt", 5))["job"]);
    assert_eq!(done["state"], "completed");
    assert_eq!(done["created"], json!([into.join("a.txt")]));

    for name in [
        "../a.txt",
        "",
        ".misty-0123456789abcdef0123456789abcdef.part",
    ] {
        assert_eq!(
            world.refused("files.receive", receive(name, 5)).0,
            "failed",
            "{name}"
        );
    }
    // Refused before anything is sent when the file isn't as it was opened.
    let mut newer = receive("a.txt", 5);
    newer["conflict"] = json!("replace");
    newer["expected"] = json!({ "size": 4, "modified_ms": item["modified_ms"] });
    let (code, why) = world.refused("files.receive", newer.clone());
    assert_eq!(code, "changed");
    assert!(why.starts_with("a.txt was changed on "), "{why}");
    newer["name"] = json!("gone.txt");
    let (code, why) = world.refused("files.receive", newer.clone());
    assert_eq!(code, "changed");
    assert!(
        why.starts_with("gone.txt was moved or deleted on "),
        "{why}"
    );
    newer["conflict"] = json!("keep_both");
    assert_eq!(world.refused("files.receive", newer).0, "failed");

    let (_, why) = world.refused("files.receive", receive("b.txt", u64::MAX));
    assert!(why.contains("enough room"), "{why}");

    let stand_in = runtime.block_on(StandIn::waiting(&[], Duration::from_secs(30)));
    stand_in.server("acc-ops");
    crate::server_api::account_changed(&stand_in.base, Some("acc-ops"));
    let job = world.ask("files.receive", receive("c.txt", 5))["job"].clone();
    world.ask("files.job_stop", json!({ "ids": [job] }));
    assert_eq!(world.finished(&job)["state"], "cancelled");
    // Taking back the yes stops what that device has running.
    let job = world.ask("files.receive", receive("c.txt", 5))["job"].clone();
    // And a request that was allowed just before that starts nothing.
    let since = super::work::now();
    super::work::stop_for(super::checks_tests::DEVICE);
    assert_eq!(world.finished(&job)["state"], "cancelled");
    let late = |since| {
        let whose = super::work::Whose {
            device: Some(super::checks_tests::DEVICE.into()),
            since: Some(since),
            ..Default::default()
        };
        super::work::begin(whose, Vec::<super::SendJob>::new())
    };
    assert!(late(since).is_err());
    assert!(late(super::work::now()).is_ok());
    crate::server_api::account_changed(&stand_in.base, None);
    assert_eq!(names(&into), ["a.txt"]);
}

#[test]
fn an_agent_reaches_only_what_this_computer_lent_it() {
    let world = World::new();
    let store = &world.desk.store;
    let file = world.write("lent/a.txt", "words");
    world.write("lent/.env", "TOKEN=1");
    world.write("lent/repo/.git/config", "");
    let other = world.write("other/b.txt", "words");
    let lent = world.root.join("lent");
    std::os::unix::fs::symlink(world.root.join("other"), lent.join("way out")).unwrap();

    let ask = |op: &str, mut args: Value| {
        args["agent"] = json!("scout");
        world.desk.call(op, args)
    };
    let code = |op: &str, args: Value| ask(op, args).unwrap_err().code;
    assert_eq!(
        code("files.list", json!({ "path": lent })),
        "agent_not_allowed"
    );

    // The refusal names the folder to ask the person about, by its real path here.
    let lacking =
        |op: &str, args: Value| super::agents::lacking(&ask(op, args).unwrap_err().message);
    let read = |folder: &Path| Some((folder.to_path_buf(), Access::Read));
    let change = |folder: &Path| Some((folder.to_path_buf(), Access::Write));
    assert_eq!(lacking("files.list", json!({ "path": lent })), read(&lent));
    assert_eq!(lacking("files.info", json!({ "path": file })), read(&lent));
    assert_eq!(
        lacking("files.info", json!({ "path": lent.join("way out/b.txt") })),
        read(&world.root.join("other"))
    );
    assert_eq!(
        lacking(
            "files.create_folder",
            json!({ "dir": lent.join("repo"), "name": "new" })
        ),
        change(&lent.join("repo"))
    );
    assert_eq!(
        lacking("files.trash", json!({ "paths": [file] })),
        change(&lent)
    );
    assert_eq!(
        lacking("files.info", json!({ "path": lent.join(".env") })),
        None,
        "what is closed to every agent isn't asked about"
    );
    // It may know where the home folder is, so that it can name a folder at all.
    let hello = ask("files.hello", json!({})).unwrap();
    assert_eq!(hello["places"], json!([]));

    super::agents::lend(store, "scout", &lent, false).unwrap();
    let listed = ask("files.list", json!({ "path": lent, "hidden": true })).unwrap();
    assert!(listed.to_string().contains("a.txt"));
    assert!(!listed.to_string().contains(".env"));
    let hello = ask("files.hello", json!({})).unwrap();
    assert_eq!(hello["places"].as_array().unwrap().len(), 1);
    assert_eq!(hello["places"][0]["path"], json!(lent));

    for (op, args) in [
        ("files.list", json!({ "path": world.root })),
        ("files.info", json!({ "path": other })),
        ("files.info", json!({ "path": lent.join("way out/b.txt") })),
        ("files.info", json!({ "path": lent.join("../other/b.txt") })),
        (
            "files.read_head",
            json!({ "path": lent.join(".env"), "limit": 10 }),
        ),
        ("files.send", json!({ "path": lent, "transfer": TRANSFER })),
        ("files.find", json!({ "query": "a", "limit": 5 })),
        ("files.put_back", json!({ "ids": [] })),
        // It may only read.
        ("files.create_folder", json!({ "dir": lent, "name": "new" })),
        ("files.rename", json!({ "path": file, "name": "c.txt" })),
        ("files.trash", json!({ "paths": [file] })),
        (
            "files.transfer",
            json!({ "paths": [file], "into": lent, "move": false, "conflict": "skip" }),
        ),
    ] {
        assert_eq!(code(op, args.clone()), "agent_not_allowed", "{op} {args}");
    }

    super::agents::lend(store, "scout", &lent, true).unwrap();
    ask("files.create_folder", json!({ "dir": lent, "name": "new" })).unwrap();
    for (op, args) in [
        (
            "files.create_folder",
            json!({ "dir": lent, "name": ".git" }),
        ),
        ("files.trash", json!({ "paths": [lent.join("repo")] })),
        ("files.trash", json!({ "paths": [lent] })),
        (
            "files.transfer",
            json!({ "paths": [other], "into": lent, "move": false, "conflict": "skip" }),
        ),
    ] {
        assert_eq!(code(op, args.clone()), "agent_not_allowed", "{op} {args}");
    }

    super::agents::take_back(store, "scout", None).unwrap();
    assert_eq!(
        code("files.list", json!({ "path": lent })),
        "agent_not_allowed"
    );
    // An agent that isn't named properly is not the person.
    for agent in [json!(""), json!(5), json!(["scout"])] {
        let args = json!({ "path": lent, "agent": agent });
        assert_eq!(world.refused("files.list", args).0, "agent_not_allowed");
    }
}

#[test]
fn a_folder_that_is_closed_to_agents_cannot_be_lent() {
    let world = World::new();
    world.write("code/.git/config", "");
    let store = &world.desk.store;
    for folder in ["code/.git", "gone"] {
        assert!(super::agents::lend(store, "scout", &world.root.join(folder), true).is_err());
    }
    assert!(super::agents::lend(store, " ", &world.root, false).is_err());
    let home = dirs::home_dir().unwrap();
    assert!(super::agents::lend(store, "scout", Path::new("/"), true).is_err());
    assert!(super::agents::lend(store, "scout", &home, false).is_err());
    assert!(super::agents::lend(store, "scout", &home.join(".ssh"), false).is_err());
}

#[test]
fn a_no_the_person_gave_here_counts_for_an_agent_on_another_computer() {
    use crate::files::agent_access::{allow, refuse};
    let world = World::new();
    world.write("lent/a.txt", "words");
    world.write("lent/box/pay/b.txt", "words");
    world.write("lent/box/a.txt", "words");
    let store = &world.desk.store;
    let lent = world.root.join("lent");
    let (held, pay) = (lent.join("box"), lent.join("box/pay"));
    let data = store.connect().unwrap();
    allow(&data, "scout", &lent, Access::Write).unwrap();
    refuse(&data, "scout", None, &pay, Access::Read).unwrap();

    let ask = |op: &str, mut args: Value| {
        args["agent"] = json!("scout");
        world.desk.call(op, args)
    };
    let listed = ask("files.list", json!({ "path": held })).unwrap();
    assert!(listed.to_string().contains("a.txt"));
    assert!(!listed.to_string().contains("pay"));
    for (op, args) in [
        ("files.list", json!({ "path": pay })),
        ("files.info", json!({ "path": pay.join("b.txt") })),
        ("files.trash", json!({ "paths": [held] })),
        ("files.send", json!({ "path": held, "transfer": TRANSFER })),
    ] {
        let refused = ask(op, args).unwrap_err();
        assert_eq!(refused.code, "agent_not_allowed", "{op}");
        // The other computer must not ask the person about it again.
        assert_eq!(super::agents::lacking(&refused.message), None, "{op}");
    }
    // A yes that comes from another computer doesn't take the no away.
    assert!(super::agents::lend(store, "scout", &pay, false).is_err());
    ask("files.list", json!({ "path": pay })).unwrap_err();
}

#[test]
fn an_agent_on_another_computer_makes_no_instructions_here() {
    let world = World::new();
    world.write("lent/gh/workflows/x.yml", "on: push");
    world.write("lent/kit/AGENTS.md", "how to work");
    world.write("lent/kit/notes.txt", "words");
    let (store, lent) = (&world.desk.store, world.root.join("lent"));
    super::agents::lend(store, "scout", &lent, true).unwrap();
    let ask = |op: &str, mut args: Value| {
        args["agent"] = json!("scout");
        world.desk.call(op, args)
    };
    ask(
        "files.create_folder",
        json!({ "dir": lent, "name": "into" }),
    )
    .unwrap();
    let copy = |path: std::path::PathBuf| json!({ "paths": [path], "into": lent.join("into"), "move": false, "conflict": "skip" });
    for (op, args) in [
        (
            "files.rename",
            json!({ "path": lent.join("gh"), "name": ".github" }),
        ),
        ("files.transfer", copy(lent.join("kit"))),
        ("files.transfer", copy(lent.join("kit/AGENTS.md"))),
    ] {
        let refused = ask(op, args.clone()).unwrap_err();
        assert_eq!(refused.code, "agent_not_allowed", "{op} {args}");
    }
    assert!(lent.join("gh/workflows/x.yml").exists());
}
