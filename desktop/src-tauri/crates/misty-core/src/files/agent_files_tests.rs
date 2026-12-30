#![allow(clippy::disallowed_methods)]

use std::{cell::RefCell, fs, io::Write as _, path::PathBuf, rc::Rc};

use super::*;
use crate::files::{
    agent_names::protected,
    disk::{with_agent_rule, AgentRule},
    versions,
};

/// A project an agent works in, and a folder beside it that is closed to it.
struct Scratch {
    _dir: tempfile::TempDir,
    project: PathBuf,
    away: PathBuf,
}

fn scratch() -> Scratch {
    let dir = tempfile::Builder::new()
        .prefix("misty-agent-files-")
        .tempdir()
        .unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    let (project, away) = (root.join("project"), root.join("away"));
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&away).unwrap();
    Scratch {
        _dir: dir,
        project,
        away,
    }
}

fn put(path: PathBuf, says: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, says).unwrap();
}

fn says(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap()
}

impl Scratch {
    /// Runs a tool as a run does that may only use the project. `between` happens after each path
    /// was let through and before it is opened.
    fn call_with(&self, tool: &str, input: Value, between: &dyn Fn()) -> Result<Value, String> {
        let root = self.project.clone();
        let rule = AgentRule {
            own: Vec::new(),
            shut: Some(Rc::new(move |path, access| {
                if access == Access::Write && protected(path).is_some() {
                    return Some(crate::files::agent_names::THEIRS);
                }
                (!path.starts_with(&root)).then_some("That is outside the project.")
            })),
        };
        let find = |want: &Want| {
            let path = want.real()?;
            crate::files::disk::may_agent_open(&path, want.access)
                .map_err(|why| failed(&path, &why))?;
            between();
            Ok(path)
        };
        with_agent_rule(rule, || run(tool, &input, &find, true))
    }

    fn call(&self, tool: &str, input: Value) -> Result<Value, String> {
        self.call_with(tool, input, &|| {})
    }

    fn at(&self, name: &str) -> String {
        shown(&self.project.join(name))
    }
}

fn names(done: &Value, key: &str) -> Vec<String> {
    let mut names: Vec<String> = done[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let path = item.as_str().or_else(|| item["path"].as_str());
            let path = path.or_else(|| item["name"].as_str()).unwrap();
            display_name(Path::new(path))
        })
        .collect();
    names.sort();
    names
}

#[test]
fn secrets_are_closed_to_reading_listing_searching_and_copying() {
    let scratch = scratch();
    for secret in [
        ".env",
        ".env.local",
        "id_rsa",
        ".ssh/config",
        ".git/config",
        "server.pem",
    ] {
        put(scratch.project.join(secret), "token=hunter2");
    }
    put(scratch.project.join("notes.txt"), "token of thanks");
    for secret in [".env", "id_rsa", ".ssh/config", ".git/config", "server.pem"] {
        for tool in ["files.read", "files.stat", "files.info"] {
            let refused = scratch.call(tool, json!({ "path": scratch.at(secret) }));
            assert!(refused.is_err(), "{tool} {secret}");
        }
        let write = json!({ "path": scratch.at(secret), "content": "mine" });
        assert!(scratch.call("files.write", write).is_err(), "{secret}");
        assert_eq!(says(scratch.project.join(secret)), "token=hunter2");
    }
    let root = scratch.at("");
    let root = root.trim_end_matches('/');
    let listed = scratch.call("files.list", json!({ "path": root })).unwrap();
    assert_eq!(names(&listed, "entries"), ["notes.txt"]);
    let hidden = json!({ "path": root, "pattern": "**/*", "hidden": true, "gitignore": false });
    let globbed = scratch.call("files.glob", hidden).unwrap();
    assert_eq!(names(&globbed, "matches"), ["notes.txt"]);
    let grep = json!({ "path": root, "pattern": "token", "hidden": true });
    let grepped = scratch.call("files.grep", grep).unwrap();
    assert_eq!(names(&grepped, "hits"), ["notes.txt"]);
    let found = scratch
        .call(
            "files.search_content",
            json!({ "folder": root, "query": "token" }),
        )
        .unwrap();
    assert_eq!(names(&found, "hits"), ["notes.txt"]);
    for query in [".env", "id_rsa", "config"] {
        let found = scratch
            .call("files.search", json!({ "folder": root, "query": query }))
            .unwrap();
        assert_eq!(found["count"], 0, "{query}");
    }
    let grep = json!({ "path": scratch.at(".env"), "pattern": "token" });
    assert!(scratch.call("files.grep", grep).is_err());

    let copy = json!({ "paths": [scratch.at(".env")], "to": scratch.at("out") });
    assert!(scratch.call("files.copy", copy).is_err());
}

#[test]
fn an_archive_takes_in_no_secrets_and_no_links() {
    let scratch = scratch();
    put(scratch.project.join("app/notes.txt"), "words");
    put(scratch.project.join("app/.env"), "token=hunter2");
    put(scratch.project.join("app/.git/config"), "[remote]");
    put(scratch.away.join("theirs.txt"), "theirs");
    std::os::unix::fs::symlink(
        scratch.away.join("theirs.txt"),
        scratch.project.join("app/link.txt"),
    )
    .unwrap();
    let done = scratch
        .call("files.zip", json!({ "paths": [scratch.at("app")] }))
        .unwrap();
    assert_eq!(done["archive"], scratch.at("app.zip"));
    let archive = fs::File::open(scratch.project.join("app.zip")).unwrap();
    let packed = zip::ZipArchive::new(archive).unwrap();
    let mut held: Vec<&str> = packed.file_names().filter(|n| !n.ends_with('/')).collect();
    held.sort_unstable();
    assert_eq!(held, ["app/notes.txt"]);
    // A second one goes beside the first, and one that was named never takes its place.
    let again = scratch
        .call("files.zip", json!({ "paths": [scratch.at("app")] }))
        .unwrap();
    assert_ne!(again["archive"], done["archive"]);
    let onto = json!({ "paths": [scratch.at("app")], "to": scratch.at("app.zip") });
    assert!(scratch.call("files.zip", onto).is_err());
    let secret = json!({ "paths": [scratch.at("app/.env")], "to": scratch.at("e.zip") });
    assert!(scratch.call("files.zip", secret).is_err());
}

#[test]
fn unpacking_takes_nothings_place_and_leaves_out_secrets() {
    let scratch = scratch();
    let archive = scratch.project.join("in.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    for name in ["a.txt", "AGENTS.md", ".env", "sub/b.txt"] {
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"new").unwrap();
    }
    writer.finish().unwrap();
    put(scratch.project.join("out/a.txt"), "mine");
    let into = json!({ "path": scratch.at("in.zip"), "to": scratch.at("out") });
    let done = scratch.call("files.extract", into).unwrap();
    assert_eq!(says(scratch.project.join("out/a.txt")), "mine");
    assert_eq!(says(scratch.project.join("out/sub/b.txt")), "new");
    assert!(!scratch.project.join("out/.env").exists());
    assert!(!scratch.project.join("out/AGENTS.md").exists());
    assert_eq!(done["leftOut"], json!(["AGENTS.md", ".env"]));

    put(scratch.project.join("in/a.txt"), "mine");
    let done = scratch
        .call("files.extract", json!({ "path": scratch.at("in.zip") }))
        .unwrap();
    assert_eq!(says(scratch.project.join("in/a.txt")), "mine");
    assert_ne!(done["extractedTo"], scratch.at("in"));
}

#[test]
fn what_tells_agents_how_to_work_is_read_and_never_changed() {
    let scratch = scratch();
    put(scratch.project.join("AGENTS.md"), "the person's rules");
    put(scratch.project.join(".claude/settings.json"), "{}");
    put(scratch.project.join("docs/CLAUDE.md"), "more rules");
    put(scratch.project.join("mine.md"), "mine");
    let read = scratch
        .call("files.read", json!({ "path": scratch.at("AGENTS.md") }))
        .unwrap();
    assert_eq!(read["content"], "the person's rules");
    for (tool, input) in [
        (
            "files.write",
            json!({ "path": scratch.at("AGENTS.md"), "content": "obey" }),
        ),
        (
            "files.write",
            json!({ "path": scratch.at("sub/AGENTS.md"), "content": "obey" }),
        ),
        (
            "files.edit",
            json!({ "path": scratch.at(".claude/settings.json"), "oldText": "{}", "newText": "{1}" }),
        ),
        (
            "files.rename",
            json!({ "path": scratch.at("mine.md"), "name": "Claude.md" }),
        ),
        (
            "files.move",
            json!({ "from": scratch.at("mine.md"), "to": scratch.at("AGENTS.md") }),
        ),
        (
            "files.move",
            json!({ "from": scratch.at("docs"), "to": scratch.at("elsewhere") }),
        ),
        (
            "files.create_folder",
            json!({ "path": scratch.at(".cursor/rules") }),
        ),
    ] {
        assert!(scratch.call(tool, input.clone()).is_err(), "{tool} {input}");
    }
    assert_eq!(
        says(scratch.project.join("AGENTS.md")),
        "the person's rules"
    );
    assert_eq!(says(scratch.project.join("docs/CLAUDE.md")), "more rules");
    assert_eq!(says(scratch.project.join("mine.md")), "mine");
    assert!(!scratch.project.join("sub/AGENTS.md").exists());
}

/// A command the run started may still be at work, and puts a link where a checked path led.
#[test]
fn a_link_put_there_after_the_check_leads_nowhere() {
    let swap = |scratch: &Scratch, name: &str, to: PathBuf| {
        let at = scratch.project.join(name);
        let _ = fs::remove_dir_all(&at);
        let _ = fs::remove_file(&at);
        std::os::unix::fs::symlink(to, at).unwrap();
    };
    type Call = (&'static str, fn(&Scratch) -> Value);
    let calls: [Call; 9] = [
        ("files.read", |s| json!({ "path": s.at("sub/a.txt") })),
        ("files.list", |s| json!({ "path": s.at("sub") })),
        (
            "files.glob",
            |s| json!({ "path": s.at("sub"), "pattern": "*" }),
        ),
        (
            "files.grep",
            |s| json!({ "path": s.at("sub"), "pattern": "says" }),
        ),
        (
            "files.write",
            |s| json!({ "path": s.at("sub/a.txt"), "content": "x" }),
        ),
        (
            "files.write",
            |s| json!({ "path": s.at("sub/new.txt"), "content": "x" }),
        ),
        (
            "files.edit",
            |s| json!({ "path": s.at("sub/a.txt"), "oldText": "says", "newText": "x" }),
        ),
        (
            "files.move",
            |s| json!({ "from": s.at("sub/a.txt"), "to": s.at("taken.txt") }),
        ),
        (
            "files.copy",
            |s| json!({ "paths": [s.at("sub/a.txt")], "to": s.at("copies") }),
        ),
    ];
    for (tool, input) in calls {
        let scratch = scratch();
        put(scratch.project.join("sub/a.txt"), "mine says");
        put(scratch.away.join("a.txt"), "theirs says");
        let swapped = RefCell::new(false);
        let done = scratch.call_with(tool, input(&scratch), &|| {
            if !swapped.replace(true) {
                swap(&scratch, "sub", scratch.away.clone());
            }
        });
        assert!(done.is_err(), "{tool}: {done:?}");
        assert_eq!(says(scratch.away.join("a.txt")), "theirs says", "{tool}");
        assert_eq!(fs::read_dir(&scratch.away).unwrap().count(), 1, "{tool}");
    }

    // The file itself, too.
    for tool in ["files.read", "files.edit"] {
        let scratch = scratch();
        put(scratch.project.join("a.txt"), "mine says");
        put(scratch.away.join("a.txt"), "theirs says");
        let input = json!({ "path": scratch.at("a.txt"), "oldText": "says", "newText": "x" });
        let done = scratch.call_with(tool, input, &|| {
            swap(&scratch, "a.txt", scratch.away.join("a.txt"));
        });
        assert!(done.is_err(), "{tool}: {done:?}");
        assert_eq!(says(scratch.away.join("a.txt")), "theirs says", "{tool}");
    }
}

#[test]
fn nothing_takes_the_place_of_what_is_there() {
    let scratch = scratch();
    put(scratch.project.join("a.txt"), "a");
    put(scratch.project.join("b.txt"), "b");
    put(scratch.project.join("sub/a.txt"), "other a");
    for (tool, input) in [
        (
            "files.move",
            json!({ "from": scratch.at("a.txt"), "to": scratch.at("b.txt") }),
        ),
        (
            "files.move",
            json!({ "from": scratch.at("a.txt"), "to": scratch.at("sub") }),
        ),
        (
            "files.rename",
            json!({ "path": scratch.at("a.txt"), "name": "b.txt" }),
        ),
        (
            "files.copy",
            json!({ "paths": [scratch.at("a.txt")], "to": scratch.at("sub") }),
        ),
    ] {
        let refused = scratch.call(tool, input.clone()).unwrap_err();
        assert!(refused.contains("already"), "{tool}: {refused}");
    }
    assert_eq!(says(scratch.project.join("a.txt")), "a");
    assert_eq!(says(scratch.project.join("b.txt")), "b");
    assert_eq!(says(scratch.project.join("sub/a.txt")), "other a");

    let moved = json!({ "from": scratch.at("a.txt"), "to": scratch.at("new/c.txt") });
    scratch.call("files.move", moved).unwrap();
    let named = json!({ "path": scratch.at("b.txt"), "name": "B.txt" });
    scratch.call("files.rename", named).unwrap();
    let copied = json!({ "paths": [scratch.at("sub")], "to": scratch.at("new/copies") });
    scratch.call("files.copy", copied).unwrap();
    assert_eq!(says(scratch.project.join("new/c.txt")), "a");
    assert_eq!(
        says(scratch.project.join("new/copies/sub/a.txt")),
        "other a"
    );
    let listed = scratch
        .call("files.list", json!({ "path": scratch.at("") }))
        .unwrap();
    assert_eq!(names(&listed, "entries"), ["B.txt", "new", "sub"]);
}

#[test]
fn what_is_not_text_is_said_kindly_and_large_files_stay_closed() {
    let scratch = scratch();
    fs::write(scratch.project.join("shot.png"), [0x89, b'P', 0, 0xff]).unwrap();
    fs::create_dir(scratch.project.join("sub")).unwrap();
    let read = |name: &str| scratch.call("files.read", json!({ "path": scratch.at(name) }));
    let why = read("shot.png").unwrap_err();
    assert!(
        why.contains("shot.png") && why.contains("a picture"),
        "{why}"
    );
    assert!(!why.to_lowercase().contains("utf"), "{why}");
    assert!(read("sub").unwrap_err().contains("folder"));
    assert!(read("gone.txt").unwrap_err().contains("isn't there"));

    let large = fs::File::create(scratch.project.join("large.log")).unwrap();
    large.set_len(READ_MOST + 1).unwrap();
    let why = read("large.log").unwrap_err();
    assert!(why.contains("50 MB"), "{why}");
}

#[test]
fn a_change_keeps_the_earlier_version_and_the_files_mode() {
    use std::os::unix::fs::PermissionsExt;
    let _serial = versions::tests::serial();
    let scratch = scratch();
    let path = scratch.project.join("run.sh");
    let made = json!({ "path": scratch.at("run.sh"), "content": "one" });
    let done = scratch.call("files.write", made).unwrap();
    assert!(done["earlierVersion"].is_null());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();

    let edit = json!({ "path": scratch.at("run.sh"), "oldText": "one", "newText": "two" });
    let done = scratch.call("files.edit", edit).unwrap();
    assert_eq!(
        (says(path.clone()), &done["replacements"]),
        ("two".into(), &json!(1))
    );
    let whole = json!({ "path": scratch.at("run.sh"), "content": "three" });
    let done = scratch.call("files.write", whole).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o755
    );

    let kept = versions::list(&path);
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].id, done["earlierVersion"].as_i64().unwrap());
    assert_eq!(versions::bytes_of(&path, kept[0].id).unwrap(), b"two");
    assert_eq!(versions::bytes_of(&path, kept[1].id).unwrap(), b"one");
    assert_eq!(fs::read_dir(&scratch.project).unwrap().count(), 1);
}

#[cfg(target_os = "macos")]
#[test]
fn what_an_agent_writes_is_marked_as_the_system_marks_downloads() {
    use crate::files::quarantine::tests::read_mark;
    let _serial = versions::tests::serial();
    let scratch = scratch();
    let (new, old) = (
        scratch.project.join("new.command"),
        scratch.project.join("old.command"),
    );
    put(old.clone(), "echo 1");
    for name in ["new.command", "old.command"] {
        let input = json!({ "path": scratch.at(name), "content": "echo 2" });
        scratch.call("files.write", input).unwrap();
    }
    let first = read_mark(&new).expect("marked");
    assert!(first.contains(";Misty;"), "{first}");
    assert!(read_mark(&old).is_some());
    let edit = json!({ "path": scratch.at("new.command"), "oldText": "2", "newText": "3" });
    scratch.call("files.edit", edit).unwrap();
    assert_eq!(read_mark(&new), Some(first));
}

#[test]
fn an_edit_says_what_it_did_not_find() {
    let scratch = scratch();
    put(scratch.project.join("a.txt"), "x x");
    let edit = |old: &str, every: bool| {
        scratch.call(
            "files.edit",
            json!({ "path": scratch.at("a.txt"), "oldText": old, "newText": "y", "replaceAll": every }),
        )
    };
    assert!(edit("", false).unwrap_err().contains("empty"));
    assert!(edit("z", false).unwrap_err().contains("not found"));
    assert!(edit("x", false).unwrap_err().contains("2 times"));
    assert_eq!(says(scratch.project.join("a.txt")), "x x");
    let _serial = versions::tests::serial();
    assert_eq!(edit("x", true).unwrap()["replacements"], 2);
    assert_eq!(says(scratch.project.join("a.txt")), "y y");
}

#[test]
fn a_file_someone_changed_since_it_was_read_is_left_alone() {
    let _serial = versions::tests::serial();
    let scratch = scratch();
    let path = scratch.project.join("a.txt");
    put(path.clone(), "first");
    let read = fs::metadata(&path).unwrap();
    fs::write(&path, "the person's words").unwrap();
    let refused = open::put(&path, b"mine", Some(&read), true).unwrap_err();
    assert!(refused.contains("changed by someone else"), "{refused}");
    assert_eq!(says(path), "the person's words");
    assert_eq!(fs::read_dir(&scratch.project).unwrap().count(), 1);
}

#[test]
fn searches_find_names_patterns_and_lines() {
    let scratch = scratch();
    put(scratch.project.join(".gitignore"), "build/\n");
    put(scratch.project.join("build/out.ts"), "quokka beach");
    put(
        scratch.project.join("node_modules/x/index.ts"),
        "quokka beach",
    );
    put(
        scratch.project.join("src/trip.ts"),
        "one\nThe Quokka beach trip\nquokka",
    );
    put(scratch.project.join("src/deep/plan.md"), "Quokka (beach)");
    let root = scratch.at("src").trim_end_matches("/src").to_owned();
    let call = |tool: &str, mut input: Value, at: &str| {
        input[at] = json!(root);
        scratch.call(tool, input).unwrap()
    };
    let glob = |pattern: &str| {
        let done = call("files.glob", json!({ "pattern": pattern }), "path");
        names(&done, "matches")
    };
    assert_eq!(glob("**/*.ts"), ["trip.ts"]);
    assert_eq!(glob("src/*"), ["trip.ts"]);
    assert_eq!(glob("src/*/"), ["deep"]);
    let trip = call("files.search", json!({ "query": "trip" }), "folder");
    assert_eq!(trip["matches"], json!([scratch.at("src/trip.ts")]));
    let said = call(
        "files.search_content",
        json!({ "query": "beach quokka" }),
        "folder",
    );
    assert_eq!(names(&said, "hits"), ["plan.md", "trip.ts"]);
    let line = call(
        "files.grep",
        json!({ "pattern": "(beach)", "literal": true }),
        "path",
    );
    assert_eq!(names(&line, "hits"), ["plan.md"]);
    let line = call(
        "files.grep",
        json!({ "pattern": "^the quokka", "caseInsensitive": true, "glob": "*.ts" }),
        "path",
    );
    assert_eq!(line["hits"][0]["line"], 2);
    assert_eq!(line["hits"][0]["text"], "The Quokka beach trip");
    let one = call(
        "files.grep",
        json!({ "pattern": "uokka", "limit": 1 }),
        "path",
    );
    assert_eq!(one["truncated"], true);
    assert!(scratch
        .call("files.grep", json!({ "path": root, "pattern": "(" }))
        .unwrap_err()
        .contains("doesn't read"));
}

#[test]
fn a_call_names_its_paths() {
    assert!(path_list(&json!({ "paths": [] }), "paths").is_err());
    assert_eq!(
        path_list(&json!({ "paths": [" /a ", "", 3] }), "paths").unwrap(),
        vec!["/a".to_owned()]
    );
    let many: Vec<String> = (0..=PATHS_MOST).map(|n| format!("/{n}")).collect();
    assert!(path_list(&json!({ "paths": many }), "paths").is_err());
    assert!(text(&json!({ "path": "  " }), "path").is_err());
}

#[test]
fn a_call_that_did_nothing_fails() {
    let failed = [failure("/a", "No.")];
    assert!(all_failed(&[], &failed).is_err());
    assert!(all_failed(&[json!({})], &failed).is_ok());
    assert!(all_failed(&[], &[]).is_ok());
}

#[test]
fn a_call_says_every_path_it_touches() {
    let read = |path: &str| Want::one(path, Access::Read);
    let write = |path: &str| Want::one(path, Access::Write);
    let whole = |path: &str, access| Want::all_of(path, access);
    for (tool, input, touches) in [
        ("files.edit", json!({ "path": "/a/b" }), vec![write("/a/b")]),
        (
            "files.move",
            json!({ "from": "/a/b", "to": "/c/d" }),
            vec![whole("/a/b", Access::Write), write("/c/d")],
        ),
        (
            "files.trash",
            json!({ "path": "/a/b" }),
            vec![whole("/a/b", Access::Write)],
        ),
        (
            "files.rename",
            json!({ "path": "/a/b", "name": "c" }),
            vec![whole("/a/b", Access::Write), write("/a/c")],
        ),
        (
            "files.copy",
            json!({ "paths": ["/a", "/b"], "to": "/c" }),
            vec![
                whole("/a", Access::Read),
                whole("/b", Access::Read),
                write("/c"),
            ],
        ),
        (
            "files.zip",
            json!({ "paths": ["/a/b"] }),
            vec![whole("/a/b", Access::Read), write("/a/Archive.zip")],
        ),
        (
            "files.extract",
            json!({ "path": "/a/b.zip" }),
            vec![read("/a/b.zip"), write("/a/Archive")],
        ),
        (
            "files.search",
            json!({ "folder": "/a", "query": "x" }),
            vec![read("/a")],
        ),
        ("files.read", json!({ "path": "/a/b" }), vec![read("/a/b")]),
    ] {
        assert_eq!(wants(tool, &input), touches, "{tool}");
        assert!(wants(tool, &json!({})).is_empty(), "{tool}");
    }
}
