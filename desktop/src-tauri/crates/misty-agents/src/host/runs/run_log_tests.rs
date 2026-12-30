use super::record_engine_output;
use crate::engine::items::{Item, ItemBody, ItemStatus};
use crate::engine::output::{Disposition, EngineOutput, TerminalOutcome, TurnTerminal};
use crate::engine::{ItemId, ThreadId, TurnId};
use misty_core::project::run_files::Before;
use misty_core::project::run_log::*;
use misty_core::project::run_snapshots as snapshots;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn item(run: &str, id: &str, status: ItemStatus, body: ItemBody) -> EngineOutput {
    let mut item = Item::new(
        ItemId::from(id),
        ThreadId::from("chat"),
        TurnId::from(run),
        1,
        body,
    );
    item.status = status;
    EngineOutput::upserted(&item)
}

fn write(path: &str) -> ItemBody {
    ItemBody::Tool {
        name: "Write".into(),
        server: None,
        input: json!({ "file_path": path, "content": "a secret" }),
        output: Some(json!("a secret")),
        pictures: Vec::new(),
    }
}

fn command(output: &str) -> ItemBody {
    ItemBody::Command {
        command: "rm a.txt".into(),
        cwd: None,
        output: Some(output.into()),
        output_truncated: false,
        exit_code: None,
        failed_output: false,
    }
}

fn end(run: &str) -> EngineOutput {
    EngineOutput::Terminal(TurnTerminal {
        thread_id: ThreadId::from("chat"),
        turn_id: TurnId::from(run),
        outcome: TerminalOutcome::Completed,
        disposition: Disposition::Reusable,
        prompt_dropped: false,
    })
}

struct Fixture {
    _dir: tempfile::TempDir,
    site: PathBuf,
    store: PathBuf,
    log: Arc<RunLog>,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    let (site, store) = (home.join("work/site"), home.join("store"));
    std::fs::create_dir_all(site.join("src")).unwrap();
    std::fs::create_dir_all(home.join("work/other")).unwrap();
    let stores = vec![home.join("none"), store.clone()];
    Fixture {
        _dir: dir,
        site,
        store,
        log: RunLog::new(move || stores.clone(), |account| account == "me"),
    }
}

#[test]
fn another_device_hears_which_files_a_step_names_but_not_what_is_in_them() {
    let f = fixture();
    let start = f.log.wait(&f.site, None);
    assert!(start.steps.is_empty() && !start.missed);
    record_engine_output(
        &f.log,
        &f.site,
        &item("run", "1", ItemStatus::Running, write("a.txt")),
    );
    for output in ["one", "one two"] {
        let news = item("run", "2", ItemStatus::Running, command(output));
        record_engine_output(&f.log, &f.site, &news);
    }
    record_engine_output(&f.log, &f.site, &end("run"));
    let heard = f.log.wait(&f.site, Some(&start.cursor));
    let steps: Vec<Option<Value>> = heard.steps.iter().map(|step| step.item.clone()).collect();
    assert_eq!(
        steps,
        [
            Some(json!({
                "id": "1", "status": "running", "type": "tool", "name": "Write",
                "input": { "file_path": f.site.join("a.txt") },
            })),
            Some(json!({
                "id": "2", "status": "running", "type": "command", "command": "rm a.txt",
            })),
            None,
        ]
    );
    assert!(heard.steps.iter().all(|step| step.run_id == "run"));
    assert!(f.log.wait(&f.site, Some(&heard.cursor)).steps.is_empty());
}

#[test]
fn only_runs_that_share_files_with_the_open_folder_are_told() {
    let f = fixture();
    let work = f.site.parent().unwrap().to_path_buf();
    let start = f.log.wait(&f.site, None).cursor;
    let step = |run: &str| item(run, "1", ItemStatus::Running, write("a.txt"));
    record_engine_output(&f.log, &work.join("other"), &step("beside"));
    record_engine_output(&f.log, &work, &step("above"));
    let line = item("above", "2", ItemStatus::Running, command(""));
    record_engine_output(&f.log, &work, &line);
    record_engine_output(&f.log, &f.site.join("src"), &step("inside"));
    let runs = |root: &Path| -> Vec<String> {
        let heard = f.log.wait(root, Some(&start));
        heard.steps.into_iter().map(|step| step.run_id).collect()
    };
    assert_eq!(runs(&f.site), ["above", "inside"]);
    assert_eq!(runs(&work), ["beside", "above", "above", "inside"]);
}

#[test]
fn a_device_that_waits_hears_at_once_and_one_that_was_away_too_long_is_told() {
    let f = fixture();
    let start = f.log.wait(&f.site, None).cursor;
    let (log, site) = (f.log.clone(), f.site.clone());
    let agent = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        record_engine_output(&log, &site, &end("run"));
    });
    assert_eq!(f.log.wait(&f.site, Some(&start)).steps.len(), 1);
    agent.join().unwrap();
    for _ in 0..=MOST_KEPT {
        record_engine_output(&f.log, &f.site, &end("run"));
    }
    for old in [start.as_str(), "another:0"] {
        let heard = f.log.wait(&f.site, Some(old));
        assert!(heard.missed && heard.steps.is_empty(), "{old}");
        assert!(!f.log.wait(&f.site, Some(&heard.cursor)).missed);
    }
}

#[test]
fn files_before_a_run_are_told_only_for_the_owners_runs_in_the_open_folder() {
    let f = fixture();
    let file = f.site.join("a.txt");
    std::fs::write(&file, "one\n").unwrap();
    for (run, account) in [("mine", "me"), ("theirs", "you")] {
        snapshots::begin_record(&f.store, run.into(), account.into(), "chat".into(), &f.site);
    }
    std::fs::write(&file, "two\n").unwrap();
    let ask =
        |root: &Path, run: &str, ended| f.log.files(root, run, &["a.txt".into()], ended).unwrap();
    let before = ask(&f.site, "mine", false).unwrap();
    assert_eq!(
        before.files[0].before,
        Before::Text {
            text: "one\n".into()
        }
    );
    assert!(ask(&f.site, "theirs", false).is_none());
    assert!(ask(&f.site, "unknown", false).is_none());
    assert!(ask(&f.site.parent().unwrap().join("other"), "mine", false).is_none());

    // The last snapshot is on its way when the run ends.
    let store = f.store.clone();
    let host = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        snapshots::finish_record(&store, "mine");
    });
    assert_eq!(ask(&f.site, "mine", true).unwrap().changed, ["a.txt"]);
    host.join().unwrap();
}
