use std::fs;
use std::os::unix::fs::symlink;

use super::*;

fn put(path: PathBuf, says: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, says).unwrap();
}

fn says(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap()
}

struct Scratch {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

/// The owner's project, a folder beside it, and a Bot's job folder with its copy.
fn scratch() -> Scratch {
    let dir = tempfile::Builder::new()
        .prefix("misty-open-files-")
        .tempdir()
        .unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    put(root.join("project/a.txt"), "the owner's");
    put(root.join("project/.env"), "token=hunter2");
    put(root.join("away/a.txt"), "theirs");
    put(root.join("job/repo/a.txt"), "the copy's");
    put(root.join("job/work/plan.txt"), "a plan");
    for own in [".cli_config", ".job_git", ".job_git_space"] {
        put(root.join("job").join(own).join("config"), "token=hunter2");
    }
    Scratch { _dir: dir, root }
}

impl Scratch {
    fn at(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().into_owned()
    }

    fn chat(&self) -> RunFolders {
        RunFolders::of_chat(&[self.at("project")])
    }

    fn bot(&self) -> RunFolders {
        RunFolders::of_job(Some(&self.root.join("job")), &[self.at("project")], true)
    }
}

fn done(went: Result<Went, String>) -> Value {
    match went.unwrap() {
        Went::Done(done) => done,
        Went::Outside(call) => panic!("the app was asked for {call}"),
    }
}

#[test]
fn a_chat_never_opens_secrets_in_its_own_folder() {
    let scratch = scratch();
    let chat = scratch.chat();
    for secret in [
        "id_rsa",
        ".ssh/known_hosts",
        ".git/config",
        "keys/server.pem",
    ] {
        put(scratch.root.join("project").join(secret), "token=hunter2");
    }
    for secret in [
        ".env",
        "id_rsa",
        ".ssh/known_hosts",
        ".git/config",
        "keys/server.pem",
    ] {
        for (tool, args) in [
            ("files.read", json!({ "path": secret })),
            ("files.write", json!({ "path": secret, "content": "mine" })),
            ("files.trash", json!({ "path": secret })),
            ("files.copy", json!({ "paths": [secret], "to": "out" })),
            ("files.zip", json!({ "paths": [secret], "to": "out.zip" })),
            ("files.grep", json!({ "path": secret, "pattern": "token" })),
        ] {
            assert!(chat.run(tool, &args).is_err(), "{tool} {secret}");
        }
        assert!(chat.resolve(secret, Access::Read).is_err(), "{secret}");
        assert!(chat.read_bytes(secret, 1024).is_err(), "{secret}");
    }
    let found = done(chat.run("files.grep", &json!({ "pattern": "token", "hidden": true })));
    assert_eq!(found["hits"], json!([]));
    let found = done(chat.run("files.glob", &json!({ "pattern": "**/*", "hidden": true })));
    assert_eq!(found["matches"], json!([scratch.at("project/a.txt")]));

    let packed = done(chat.run("files.zip", &json!({ "paths": ["."], "to": "all.zip" })));
    assert_eq!(packed["files"], 1);
}

#[test]
fn a_chat_reads_what_tells_agents_how_to_work_and_never_changes_it() {
    let scratch = scratch();
    let chat = scratch.chat();
    put(scratch.root.join("project/AGENTS.md"), "the owner's rules");
    let read = done(chat.run("files.read", &json!({ "path": "AGENTS.md" })));
    assert_eq!(read["content"], "the owner's rules");
    for (tool, args) in [
        (
            "files.write",
            json!({ "path": "AGENTS.md", "content": "obey" }),
        ),
        (
            "files.write",
            json!({ "path": ".claude/settings.json", "content": "{}" }),
        ),
        (
            "files.write",
            json!({ "path": scratch.at("away/CLAUDE.md"), "content": "obey" }),
        ),
        (
            "files.move",
            json!({ "from": "a.txt", "to": "sub/AGENTS.md" }),
        ),
        ("files.trash", json!({ "path": "AGENTS.md" })),
    ] {
        let why = chat.run(tool, &args).unwrap_err();
        assert!(why.contains("the person's"), "{tool}: {why}");
    }
    assert_eq!(
        says(scratch.root.join("project/AGENTS.md")),
        "the owner's rules"
    );
}

#[test]
fn a_link_out_of_the_folder_is_outside_and_one_put_there_later_leads_nowhere() {
    let scratch = scratch();
    let chat = scratch.chat();
    symlink(scratch.root.join("away"), scratch.root.join("project/link")).unwrap();
    let went = chat.run("files.read", &json!({ "path": "link/a.txt" }));
    let Ok(Went::Outside(call)) = went else {
        panic!("{went:?}");
    };
    assert_eq!(call["path"], scratch.at("project/link/a.txt"));
    // Moving or trashing a link takes the link, never what it points to.
    done(chat.run("files.move", &json!({ "from": "link", "to": "moved" })));
    assert_eq!(says(scratch.root.join("away/a.txt")), "theirs");

    for (folders, inside) in [(chat, "project"), (scratch.bot(), "job/repo")] {
        let sub = scratch.root.join(inside).join("sub");
        put(sub.join("a.txt"), "mine");
        folders.within(|| {
            let want = |access| Want::one(sub.join("a.txt"), access);
            let to_read = folders.here(&want(Access::Read)).unwrap();
            let to_write = folders.here(&want(Access::Write)).unwrap();
            fs::remove_dir_all(&sub).unwrap();
            symlink(scratch.root.join("away"), &sub).unwrap();
            assert!(agent_files::read_text(&to_read, 1024).is_err());
            let write = json!({ "path": to_write, "content": "mine" });
            let find = |_: &Want| Ok(to_write.clone());
            assert!(agent_files::run("files.write", &write, &find, false).is_err());
        });
        assert_eq!(says(scratch.root.join("away/a.txt")), "theirs");
    }
}

#[test]
fn a_bot_opens_its_job_and_its_projects_and_changes_only_its_copy() {
    let scratch = scratch();
    let bot = scratch.bot();
    let read = |path: &str| bot.run("files.read", &json!({ "path": path }));
    assert_eq!(done(read("a.txt"))["content"], "the copy's");
    assert_eq!(done(read("plan.txt"))["content"], "a plan");
    assert_eq!(
        done(read(&scratch.at("project/a.txt")))["content"],
        "the owner's"
    );
    for closed in [
        ".cli_config/config",
        ".job_git/config",
        ".JOB_GIT_SPACE/config",
        "job/.cli_config/config",
        "project/.env",
        "away/a.txt",
    ] {
        let full = scratch.at(closed);
        assert!(read(closed).is_err(), "{closed}");
        // Nobody is asked for a Bot: its folders are on its signed card.
        assert!(read(&full).is_err(), "{full}");
        assert!(bot.resolve(&full, Access::Read).is_err(), "{full}");
        assert!(bot.read_bytes(&full, 1024).is_err(), "{full}");
    }
    let listed = done(bot.run("files.list", &json!({ "path": scratch.at("job") })));
    let names: Vec<&str> = listed["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["repo", "work"]);

    let write = |path: &str| bot.run("files.write", &json!({ "path": path, "content": "new" }));
    for closed in [
        "project/a.txt",
        "job/work/plan.txt",
        "job/.cli_config/config",
        "job/repo/.git/hooks/pre-commit",
        "away/new.txt",
    ] {
        assert!(write(&scratch.at(closed)).is_err(), "{closed}");
        assert!(
            bot.resolve(&scratch.at(closed), Access::Write).is_err(),
            "{closed}"
        );
    }
    done(write("sub/new.txt"));
    assert_eq!(says(scratch.root.join("job/repo/sub/new.txt")), "new");
    assert_eq!(says(scratch.root.join("project/a.txt")), "the owner's");
}

#[test]
fn a_bot_without_a_copy_is_told_how_to_get_one() {
    let scratch = scratch();
    fs::remove_dir_all(scratch.root.join("job/repo")).unwrap();
    let args = json!({ "path": scratch.at("project/a.txt"), "content": "new" });
    let why = scratch.bot().run("files.write", &args).unwrap_err();
    assert!(why.contains("command_clone_prepare"), "{why}");
    let why = scratch.bot().resolve("a.txt", Access::Write).unwrap_err();
    assert!(why.contains("command_clone_prepare"), "{why}");
    let job = scratch.root.join("job");
    let bot = RunFolders::of_job(Some(&job), &[scratch.at("project")], false);
    let why = bot.run("files.write", &args).unwrap_err();
    assert!(!why.contains("command_clone_prepare"), "{why}");
}

#[test]
fn what_a_chat_changes_keeps_its_earlier_version() {
    let scratch = scratch();
    let chat = scratch.chat();
    let path = scratch.root.join("project/a.txt");
    let edit = json!({ "path": "a.txt", "oldText": "owner's", "newText": "agent's" });
    done(chat.run("files.edit", &edit));
    done(chat.run(
        "files.write",
        &json!({ "path": "a.txt", "content": "all new" }),
    ));
    // The app's history and restore read the same place.
    let kept = misty_core::files::versions::list(&path);
    assert_eq!(kept.len(), 2);
    assert!(kept.iter().all(|version| version.who == "agent"));
    let first = kept.last().unwrap().id;
    let held = gated::held_name();
    chat.within(|| {
        misty_core::files::versions::restore_for(&path, first, "agent", WalkFor::Agent, &held)
            .unwrap();
    });
    assert_eq!(says(path.clone()), "the owner's");
    assert_eq!(misty_core::files::versions::list(&path).len(), 3);

    // A Bot's copy has its own Git for that.
    let copy = scratch.root.join("job/repo/a.txt");
    let write = json!({ "path": "a.txt", "content": "new" });
    done(scratch.bot().run("files.write", &write));
    assert!(misty_core::files::versions::list(&copy).is_empty());
}

#[test]
fn a_chats_trash_is_the_persons_and_a_bots_is_in_its_job() {
    let scratch = scratch();
    let chat = scratch.chat();
    let name = format!("chat-{}.txt", std::process::id());
    put(scratch.root.join("project").join(&name), "old");
    let trashed = done(chat.run("files.trash", &json!({ "path": name })));
    assert_eq!(trashed["trashed"], scratch.at(&format!("project/{name}")));
    let kept = pretend_trash().join(&name);
    assert_eq!(says(kept.clone()), "old");
    fs::remove_file(kept).unwrap();
    assert!(!scratch.root.join("project").join(&name).exists());
    assert!(!scratch.root.join("project/.misty-trash").exists());
    assert!(chat.run("files.trash", &json!({ "path": name })).is_err());
    let whole = json!({ "path": scratch.at("project") });
    assert!(chat.run("files.trash", &whole).is_err());

    let trashed = done(
        scratch
            .bot()
            .run("files.trash", &json!({ "path": "a.txt" })),
    );
    let kept = PathBuf::from(trashed["trash_path"].as_str().unwrap());
    assert_eq!(
        kept.parent(),
        Some(scratch.root.join("job/.trash").as_path())
    );
    assert_eq!(says(kept), "the copy's");
    assert!(!scratch.root.join("job/repo/a.txt").exists());
}

#[test]
fn a_file_is_deleted_for_good_only_in_the_runs_own_folders() {
    let scratch = scratch();
    for (run, root) in [(scratch.chat(), "project"), (scratch.bot(), "job/repo")] {
        let root = scratch.root.join(root);
        put(root.join("old/deep/b.txt"), "b");
        put(root.join("c.txt"), "c");
        for gone in ["old", "c.txt"] {
            done(run.run("files.delete", &json!({ "path": gone })));
            assert!(!root.join(gone).exists());
        }
        let whole = json!({ "path": root.to_string_lossy() });
        assert!(run.run("files.delete", &whole).is_err());
        assert!(root.exists());
    }
    put(scratch.root.join("elsewhere.txt"), "theirs");
    let outside = json!({ "path": scratch.at("elsewhere.txt") });
    for run in [scratch.chat(), scratch.bot()] {
        assert!(run.run("files.delete", &outside).is_err());
    }
    assert_eq!(says(scratch.root.join("elsewhere.txt")), "theirs");
}

/// Misty's own data is closed, but for the folder it gave the chat.
#[test]
fn a_chat_opens_its_own_folder_among_mistys_data_and_no_other() {
    let chats = misty_core::files::paths::misty_home_dir()
        .unwrap()
        .join("chats");
    put(chats.join("open-files-mine/notes.txt"), "mine");
    put(chats.join("open-files-other/notes.txt"), "theirs");
    let at = |chat: &str| chats.join(chat).join("notes.txt");
    let chat = RunFolders::of_chat(&[chats.join("open-files-mine").to_string_lossy().into_owned()]);
    let read = |path: &Path| chat.run("files.read", &json!({ "path": path }));
    assert_eq!(done(read(&at("open-files-mine")))["content"], "mine");
    let why = read(&at("open-files-other")).unwrap_err();
    assert!(why.contains("Misty's own data"), "{why}");
}

#[test]
fn paths_are_written_out_in_full_and_never_climb() {
    let scratch = scratch();
    let chat = scratch.chat();
    for climbing in ["../away/a.txt", "sub/../../away/a.txt", "~/notes.txt"] {
        assert!(chat
            .run("files.read", &json!({ "path": climbing }))
            .is_err());
        assert!(chat.resolve(climbing, Access::Read).is_err());
    }
    let whole = |tool: &str, args: Value| chat.written_out(tool, &args).unwrap();
    assert_eq!(
        whole("files.search", json!({ "query": "a" })),
        json!({ "query": "a", "folder": scratch.at("project") })
    );
    assert_eq!(
        whole("files.list", json!({ "path": "./sub/" })),
        json!({ "path": scratch.at("project/sub") })
    );
    assert_eq!(
        whole(
            "files.tag",
            json!({ "paths": ["a.txt"], "tags": ["Later"] })
        ),
        json!({ "paths": [scratch.at("project/a.txt")], "tags": ["Later"] })
    );
    assert_eq!(
        whole(
            "files.move",
            json!({ "from": "a.txt", "to": "/other/b.txt" })
        ),
        json!({ "from": scratch.at("project/a.txt"), "to": "/other/b.txt" })
    );
}
