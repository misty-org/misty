#![allow(clippy::disallowed_methods)]

use super::*;
use crate::engines::fake_acp::FakeAcp;

struct HermesHome {
    previous: Option<std::ffi::OsString>,
}

impl HermesHome {
    fn set(path: &Path) -> Self {
        let previous = std::env::var_os("HERMES_HOME");
        std::env::set_var("HERMES_HOME", path);
        Self { previous }
    }
}

impl Drop for HermesHome {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => std::env::set_var("HERMES_HOME", value),
            None => std::env::remove_var("HERMES_HOME"),
        }
    }
}

fn context(folder: &Path, args: &str) -> Context {
    Context {
        engine: "hermes".into(),
        account: "ana".into(),
        conversation: "chat".into(),
        folder: Some(folder.to_path_buf()),
        session: Some("s-1".into()),
        args: args.into(),
        db: database::store::Store::at(folder.join("data/misty.db")),
    }
}

fn shown(output: &Output) -> Value {
    serde_json::to_value(output).unwrap()
}

fn git(store: &Path, work: &Path, args: &[&str], date: &str) {
    let status = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Hermes",
            "-c",
            "user.email=hermes@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_DIR", store)
        .env("GIT_WORK_TREE", work)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .current_dir(work)
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
}

#[tokio::test]
async fn rollback_lists_this_folders_checkpoints_newest_first() {
    let _held = crate::engines::support::paths::HOME_ENV_LOCK.lock();
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let folder = work.path().canonicalize().unwrap();
    let _hermes = HermesHome::set(home.path());
    let store = home.path().join("checkpoints").join("store");
    std::fs::create_dir_all(&store).unwrap();
    git(
        &store,
        &folder,
        &["init", "--quiet"],
        "2026-11-30T09:15:00+00:00",
    );
    std::fs::write(folder.join("notes.md"), "one\n").unwrap();
    git(&store, &folder, &["add", "-A"], "2026-11-30T09:15:00+00:00");
    git(
        &store,
        &folder,
        &["commit", "--quiet", "-m", "before write_file"],
        "2026-11-30T09:15:00+00:00",
    );
    std::fs::write(folder.join("notes.md"), "one\ntwo\n").unwrap();
    git(&store, &folder, &["add", "-A"], "2026-11-30T10:45:00+00:00");
    git(
        &store,
        &folder,
        &["commit", "--quiet", "-m", "before patch"],
        "2026-11-30T10:45:00+00:00",
    );
    let hash = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(folder.to_string_lossy().as_bytes()))
    };
    git(
        &store,
        &folder,
        &[
            "update-ref",
            &format!("refs/hermes/{}", &hash[..16]),
            "HEAD",
        ],
        "2026-11-30T10:45:00+00:00",
    );

    let listed = shown(
        &hermes_rollback(&context(&folder, ""), &folder)
            .await
            .unwrap(),
    );
    let section = &listed["sections"][0];
    assert_eq!(section["heading"], folder.display().to_string());
    let rows = section["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{listed}");
    assert_eq!(rows[0]["label"], "1");
    let newest = rows[0]["value"].as_str().unwrap();
    assert!(
        newest.contains("2026-11-30 10:45  before patch"),
        "{newest}"
    );
    assert!(newest.contains("1 file changed"), "{newest}");
    let oldest = rows[1]["value"].as_str().unwrap();
    assert!(
        oldest.ends_with("2026-11-30 09:15  before write_file"),
        "{oldest}"
    );

    let elsewhere = tempfile::tempdir().unwrap();
    let other = elsewhere.path().canonicalize().unwrap();
    let none = shown(&hermes_rollback(&context(&other, ""), &other).await.unwrap());
    assert!(none["sections"][0].get("rows").is_none(), "{none}");
}

#[test]
fn agents_read_hermes_process_list_from_its_home() {
    let _held = crate::engines::support::paths::HOME_ENV_LOCK.lock();
    let home = tempfile::tempdir().unwrap();
    let _hermes = HermesHome::set(home.path());
    let empty = shown(&hermes_agents().unwrap());
    assert_eq!(empty["sections"][0]["heading"], "Running processes (0)");

    let long_command = format!("python {}", "x".repeat(120));
    let now = chrono::Utc::now().timestamp() as f64;
    let processes = json!([
        {"session_id": "proc_1", "pid": 42, "started_at": now - 30.0, "command": "npm  run   dev"},
        {"session_id": "proc_2", "pid": 43, "command": long_command},
        {"session_id": "exited", "command": "no pid"},
    ]);
    std::fs::write(
        home.path().join("processes.json"),
        format!("\u{feff}{processes}"),
    )
    .unwrap();
    let listed = shown(&hermes_agents().unwrap());
    let section = &listed["sections"][0];
    assert_eq!(section["heading"], "Running processes (2)");
    let rows = section["rows"].as_array().unwrap();
    assert_eq!(rows[0]["label"], "proc_1");
    assert!(rows[0]["value"].as_str().unwrap().ends_with("npm run dev"));
    let long = rows[1]["value"].as_str().unwrap();
    assert_eq!(long.chars().count(), 91);
    assert!(long.ends_with('…'));

    std::fs::write(home.path().join("processes.json"), "not json").unwrap();
    let broken = shown(&hermes_agents().unwrap());
    assert_eq!(broken["sections"][0]["heading"], "Running processes (0)");
}

#[cfg(unix)]
#[tokio::test]
async fn markdown_saves_land_where_asked_or_in_hermes_saved_folder() {
    let Some(fake) = FakeAcp::new(json!({
        "cli": {"sessions export": {"file": "export", "body": "# Transcript\n\nhello\n"}},
    })) else {
        return;
    };
    let _path = fake.on_path("hermes");
    let home = tempfile::tempdir().unwrap();
    let _hermes = HermesHome::set(home.path());
    let folder = fake.workspace().to_path_buf();

    let named = hermes_save(&context(&folder, "markdown notes/chat.md"), &folder, "s-1")
        .await
        .unwrap();
    assert!(shown(&named).to_string().contains("Markdown"));
    assert_eq!(
        std::fs::read_to_string(folder.join("notes/chat.md")).unwrap(),
        "# Transcript\n\nhello\n"
    );
    let argv = fake.argv();
    let scratch = argv
        .windows(2)
        .find(|pair| pair[0] == "export")
        .map(|pair| PathBuf::from(&pair[1]))
        .unwrap();
    assert!(!scratch.exists());
    assert!(argv.windows(2).any(|pair| pair == ["--format", "md"]));

    hermes_save(&context(&folder, "md"), &folder, "s-1")
        .await
        .unwrap();
    let saved: Vec<PathBuf> = std::fs::read_dir(home.path().join("sessions/saved"))
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    assert_eq!(saved.len(), 1);
    let name = saved[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("hermes_conversation_") && name.ends_with(".md"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_markdown_export_that_writes_nothing_is_an_error() {
    let Some(fake) = FakeAcp::new(json!({"cli": {"sessions export": {"stdout": "ok\n"}}})) else {
        return;
    };
    let _path = fake.on_path("hermes");
    let folder = fake.workspace().to_path_buf();
    let error = hermes_save(&context(&folder, "md out.md"), &folder, "s-1")
        .await
        .unwrap_err();
    assert!(!error.is_empty());
    assert!(!folder.join("out.md").exists());
}
