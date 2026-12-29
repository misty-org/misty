//! The changing tools as an agent's call runs them: with the person's answers looked at again for
//! what is really opened, and with the files that tell agents how to work left alone.
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use misty_core::storage::store::Store;

use super::*;
use crate::files::agent_access::allow;
use crate::files::agent_authorize::{within, AgentCaller, Kept};
use crate::files::{gated, versions};
use misty_core::files::disk::WalkFor;

struct Lent {
    _dir: tempfile::TempDir,
    folder: PathBuf,
    outside: PathBuf,
    store: Store,
}

fn lent() -> Lent {
    let dir = tempfile::Builder::new()
        .prefix("misty-agent-reach-")
        .tempdir()
        .unwrap();
    let root = misty_core::files::resolve_real_path(dir.path()).unwrap();
    let (folder, outside) = (root.join("lent"), root.join("outside"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    let store = Store::at(root.join("data").join("misty.db"));
    let data = store.connect().unwrap();
    allow(&data, "scout", &folder, misty_core::files::Access::Write).unwrap();
    Lent {
        _dir: dir,
        folder,
        outside,
        store,
    }
}

impl Lent {
    fn call<T>(&self, work: impl FnOnce() -> T) -> T {
        self.call_as("test", work)
    }

    fn call_as<T>(&self, op: &str, work: impl FnOnce() -> T) -> T {
        let caller = AgentCaller {
            kept: Kept::Store(self.store.clone()),
            agent: "scout".into(),
            chat: String::new(),
            run: String::new(),
            op: op.into(),
        };
        within(caller, work)
    }

    /// A call as it runs once the person was asked.
    fn run(&self, tool: &str, input: &Value) -> Result<Value, String> {
        self.call_as(tool, || on_disk(tool, input))
    }

    /// What was noted: the tool, how it went, and what a change replaced.
    fn noted(&self) -> Vec<(String, String, Option<String>)> {
        let connection = self.store.connect().unwrap();
        let mut rows = connection
            .prepare("SELECT op, result, replaced FROM agent_file_audit ORDER BY id")
            .unwrap();
        let found = rows
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap();
        found.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn put(&self, name: &str) -> String {
        let path = self.folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "x").unwrap();
        self.at(name)
    }

    fn at(&self, name: &str) -> String {
        self.folder.join(name).display().to_string()
    }
}

#[test]
fn a_folder_swapped_after_the_check_is_not_opened() {
    let lent = lent();
    std::fs::write(lent.outside.join("a.txt"), "not lent").unwrap();
    symlink(&lent.outside, lent.folder.join("sub")).unwrap();
    lent.call(|| {
        // Each tool checks the path first. This is what it opens after that.
        let agent = WalkFor::Agent;
        let write = misty_core::files::Access::Write;
        assert!(gated::dir(&lent.folder.join("sub"), write, agent).is_err());
        assert!(gated::parent_for(&lent.folder.join("sub/a.txt"), write, agent).is_err());
        assert!(gated::open_read_for(&lent.folder.join("sub/a.txt"), agent).is_err());
        assert!(gated::parent_for(&lent.folder.join("new.txt"), write, agent).is_ok());
        assert!(gated::parent_for(&lent.folder, write, agent).is_ok());
    });
}

#[test]
fn a_new_name_does_not_make_a_workflow() {
    let lent = lent();
    let made = lent.put("gh/workflows/x.yml");
    let folder = lent.at("gh");
    let rename = |name: &str| lent.run("files.rename", &json!({ "path": folder, "name": name }));
    let error = rename(".github").unwrap_err();
    assert!(error.contains("workflows"), "{error}");
    assert!(rename("ci").is_ok());
    assert!(!Path::new(&made).exists());
}

#[test]
fn a_folder_with_instructions_stays_and_a_copy_leaves_them_out() {
    let lent = lent();
    lent.put("pack/AGENTS.md");
    lent.put("pack/notes.txt");
    lent.put("pack/node_modules/a/CLAUDE.md");
    std::fs::create_dir(lent.folder.join("into")).unwrap();
    let input = json!({ "from": lent.at("pack"), "to": lent.at("into/pack") });
    let error = lent.run("files.move", &input).unwrap_err();
    assert!(error.contains("AGENTS.md"), "{error}");
    let input = json!({ "paths": [lent.at("pack")], "to": lent.at("into") });
    let copied = lent.run("files.copy", &input).unwrap();
    let left_out = copied["leftOut"].as_array().unwrap();
    assert!(
        left_out
            .iter()
            .any(|one| one["path"].as_str().unwrap().ends_with("pack/AGENTS.md")),
        "{copied}"
    );
    assert!(lent.folder.join("into/pack/notes.txt").exists());
    assert!(!lent.folder.join("into/pack/AGENTS.md").exists());
}

#[test]
fn an_archive_is_unpacked_without_instructions_and_secrets() {
    let lent = lent();
    let archive = lent.folder.join("pack.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
    for name in [
        "notes.txt",
        "CLAUDE.md",
        ".github/workflows/x.yml",
        ".env",
        "src/a.rs",
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"x").unwrap();
    }
    zip.finish().unwrap();
    let answer = lent
        .run(
            "files.extract",
            &json!({ "path": archive.display().to_string() }),
        )
        .unwrap();
    assert_eq!(answer["files"], 2);
    assert_eq!(answer["leftOut"].as_array().unwrap().len(), 3);
    let made = lent.folder.join("pack");
    assert!(made.join("notes.txt").exists() && made.join("src/a.rs").exists());
    for name in ["CLAUDE.md", ".github", ".env"] {
        assert!(!made.join(name).exists(), "{name}");
    }
}

/// Every tool that works the same in both programs, on a file outside the folders the agent has.
fn away(lent: &Lent) -> Vec<(&'static str, Value)> {
    let file = lent.outside.join("a.txt");
    let (folder, new) = (lent.outside.clone(), lent.outside.join("new"));
    vec![
        ("files.list", json!({ "path": folder })),
        ("files.info", json!({ "path": file })),
        ("files.stat", json!({ "path": file })),
        ("files.read", json!({ "path": file })),
        ("files.search", json!({ "folder": folder, "query": "a" })),
        ("files.glob", json!({ "path": folder, "pattern": "*" })),
        ("files.grep", json!({ "path": folder, "pattern": "quokka" })),
        (
            "files.search_content",
            json!({ "folder": folder, "query": "quokka" }),
        ),
        ("files.write", json!({ "path": file, "content": "mine" })),
        (
            "files.edit",
            json!({ "path": file, "oldText": "quokka", "newText": "mine" }),
        ),
        ("files.create_folder", json!({ "path": new })),
        ("files.rename", json!({ "path": file, "name": "b.txt" })),
        ("files.move", json!({ "from": file, "to": new })),
        ("files.copy", json!({ "paths": [file], "to": lent.folder })),
        (
            "files.zip",
            json!({ "paths": [file], "to": lent.folder.join("a.zip") }),
        ),
    ]
}

#[test]
fn a_call_that_runs_without_the_person_s_yes_does_nothing() {
    let lent = lent();
    let file = lent.outside.join("a.txt");
    std::fs::write(&file, "quokka").unwrap();
    for (tool, input) in away(&lent) {
        let error = lent.run(tool, &input).unwrap_err();
        assert!(!error.contains("quokka"), "{tool}: {error}");
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "quokka");
    assert_eq!(std::fs::read_dir(&lent.outside).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(&lent.folder).unwrap().count(), 0);
    let data = lent.store.connect().unwrap();
    let let_through: i64 = data
        .query_row(
            "SELECT count(*) FROM agent_file_audit WHERE result = 'ok' AND path LIKE ?1 || '%'",
            [lent.outside.to_string_lossy()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(let_through, 0);

    // The same calls work once the person said yes, and each is noted.
    allow(&data, "scout", &lent.outside, Access::Write).unwrap();
    for (tool, input) in away(&lent) {
        std::fs::write(&file, "quokka").unwrap();
        lent.run(tool, &input)
            .unwrap_or_else(|error| panic!("{tool}: {error}"));
        let (op, went, _) = lent.noted().pop().unwrap();
        assert_eq!((op.as_str(), went.as_str()), (tool, "ok"));
        let _ = std::fs::remove_file(lent.outside.join("b.txt"));
        let _ = std::fs::remove_dir(lent.outside.join("new"));
    }
}

#[test]
fn a_change_is_noted_with_the_version_it_replaced_which_comes_back() {
    let lent = lent();
    let path = PathBuf::from(lent.put("plan.md"));
    let write = json!({ "path": path, "content": "second" });
    let done = lent.run("files.write", &write).unwrap();
    let version = done["earlierVersion"].as_i64().unwrap();
    assert_eq!(
        lent.noted().pop().unwrap(),
        (
            "files.write".into(),
            "ok".into(),
            Some(format!("version:{version}"))
        )
    );
    let listed = lent
        .call(|| history::history(&json!({ "path": path })))
        .unwrap();
    let replaced = &listed["changes"][0]["replaced"];
    assert_eq!(replaced, &json!(format!("version:{version}")));
    assert_eq!(listed["versions"][0]["id"], version);
    lent.call(|| {
        let kept = |input: Value| history::kept(&path, &input);
        assert_eq!(
            kept(json!({ "replaced": replaced })),
            Ok(history::Kept::AsVersion(version))
        );
        assert!(kept(json!({ "replaced": "version:0" })).is_err());
        history::bring_back(&path, version).unwrap();
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
    assert_eq!(versions::list(&path).len(), 2);
}

#[test]
fn what_the_background_program_kept_is_listed_and_brought_back() {
    let lent = lent();
    let path = PathBuf::from(lent.put("notes.md"));
    let edit = json!({ "path": path, "oldText": "x", "newText": "changed" });
    let find = |want: &Want| want.real();
    agent_files::run("files.edit", &edit, &find, true).unwrap();
    let listed = lent
        .call(|| history::history(&json!({ "path": path })))
        .unwrap();
    assert_eq!(listed["versions"].as_array().unwrap().len(), 1);
    assert_eq!(listed["versions"][0]["who"], "agent");
    let version = listed["versions"][0]["id"].as_i64().unwrap();
    lent.call(|| history::bring_back(&path, version)).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
    // A folder the agent has no yes for stays as it is.
    let other = lent.outside.join("b.md");
    std::fs::write(&other, "x").unwrap();
    let edit = json!({ "path": other, "oldText": "x", "newText": "changed" });
    agent_files::run("files.edit", &edit, &find, true).unwrap();
    let version = versions::list(&other)[0].id;
    assert!(lent.call(|| history::bring_back(&other, version)).is_err());
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "changed");
}

#[test]
fn only_what_may_leave_goes_to_the_trash() {
    let lent = lent();
    let plain = lent.put("a.txt");
    lent.put("pack/AGENTS.md");
    symlink(&lent.outside, lent.folder.join("link")).unwrap();
    let to_trash = |path: String| lent.call(|| changes::to_trash(&json!({ "path": path })));
    assert_eq!(to_trash(plain.clone()), Ok(PathBuf::from(plain)));
    // A link goes itself, and what it points to stays.
    assert_eq!(to_trash(lent.at("link")), Ok(lent.folder.join("link")));
    for kept in [
        lent.at("pack"),
        lent.at("pack/AGENTS.md"),
        lent.at("none"),
        lent.outside.display().to_string(),
    ] {
        assert!(to_trash(kept.clone()).is_err(), "{kept}");
    }
}

#[test]
fn an_answer_that_is_too_long_to_hand_over_says_what_to_do() {
    let lent = lent();
    let path = lent.folder.join("long.txt");
    std::fs::write(&path, "a".repeat(MOST_ANSWER)).unwrap();
    let error = lent
        .run("files.read", &json!({ "path": path }))
        .unwrap_err();
    assert!(error.contains("files_copy"), "{error}");
}
