//! The changing tools as an agent's call runs them: with the person's answers looked at again for
//! what is really opened, and with the files that tell agents how to work left alone.
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use storage::store::Store;

use super::*;
use crate::files::agent_access::allow;
use crate::files::agent_authorize::{within, AgentCaller, Kept};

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
    let root = ::files::resolve_real_path(dir.path()).unwrap();
    let (folder, outside) = (root.join("lent"), root.join("outside"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    let store = Store::at(root.join("data").join("misty.db"));
    let data = store.connect().unwrap();
    allow(&data, "scout", &folder, ::files::Access::Write).unwrap();
    Lent {
        _dir: dir,
        folder,
        outside,
        store,
    }
}

impl Lent {
    fn call<T>(&self, work: impl FnOnce() -> T) -> T {
        let caller = AgentCaller {
            kept: Kept::Store(self.store.clone()),
            agent: "scout".into(),
            chat: String::new(),
            run: String::new(),
            op: "test".into(),
        };
        within(caller, work)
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
        let agent = walk::WalkFor::Agent;
        let write = ::files::Access::Write;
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
    lent.call(|| {
        let error = changes::rename(&json!({ "path": folder, "name": ".github" })).unwrap_err();
        assert!(error.contains("workflows"), "{error}");
        assert!(changes::rename(&json!({ "path": folder, "name": "ci" })).is_ok());
    });
    assert!(!Path::new(&made).exists());
}

#[test]
fn a_folder_with_instructions_stays_and_a_copy_leaves_them_out() {
    let lent = lent();
    lent.put("pack/AGENTS.md");
    lent.put("pack/notes.txt");
    lent.put("pack/node_modules/a/CLAUDE.md");
    std::fs::create_dir(lent.folder.join("into")).unwrap();
    let input = json!({ "paths": [lent.at("pack")], "to": lent.at("into") });
    lent.call(|| {
        let error = changes::transfer(&input, false).unwrap_err();
        assert!(error.contains("AGENTS.md"), "{error}");
        let copied = changes::transfer(&input, true).unwrap();
        let left = copied["copied"][0]["leftOut"].as_array().unwrap();
        let left_out = |end: &str| {
            left.iter()
                .any(|one| one["path"].as_str().unwrap().ends_with(end))
        };
        assert!(left_out("pack/AGENTS.md"), "{copied}");
    });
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
        .call(|| archive::extract(&json!({ "path": archive.display().to_string() })))
        .unwrap();
    assert_eq!(answer["files"], 2);
    assert_eq!(answer["leftOut"].as_array().unwrap().len(), 3);
    let made = lent.folder.join("pack");
    assert!(made.join("notes.txt").exists() && made.join("src/a.rs").exists());
    for name in ["CLAUDE.md", ".github", ".env"] {
        assert!(!made.join(name).exists(), "{name}");
    }
}
