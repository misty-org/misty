//! Copies between this computer and another, whose own checks and operations answer behind the
//! stand-in server. Both are this process, each with a queue of its own and a folder of its own.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use jobs::{Jobs, Kinds, Outcome};
use serde_json::{json, Value};

use super::super::{
    agents::lend,
    checks_tests::{FilesOn, TestDesk, KEY},
    stand_in::{StandIn, FAR},
};
use super::between::{BetweenJob, Carried, End};
use crate::files::{
    transfer::{Resolution, TransferOp},
    undo,
};

const PERSON: &str = "person-between";

struct World {
    stand_in: StandIn,
    desk: Arc<TestDesk>,
    /// The other computer answers as if nobody were there.
    asleep: Arc<AtomicBool>,
    /// A file somebody saves there just before this is asked for.
    saves: Arc<Mutex<Option<(&'static str, String)>>>,
    queue: Jobs,
    _dir: tempfile::TempDir,
    root: PathBuf,
    _on: FilesOn,
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

impl World {
    async fn new() -> Self {
        crate::background::start_for_tests();
        let on = FilesOn::new();
        let dir = tempfile::Builder::new()
            .prefix("misty-between-")
            .tempdir()
            .unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for folder in ["here", "there"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let desk = Arc::new(TestDesk::new());
        desk.answer(KEY, true);
        let asleep = Arc::new(AtomicBool::new(false));
        let saves = Arc::new(Mutex::new(None::<(&'static str, String)>));
        let (far, sleeps, saved) = (desk.clone(), asleep.clone(), saves.clone());
        let stand_in = StandIn::with_computer(move |op, args| {
            if let Some((_, path)) = saved.lock().unwrap().take_if(|(before, _)| *before == op) {
                std::fs::write(path, "newer words").unwrap();
            }
            if sleeps.load(Ordering::SeqCst) {
                return json!({ "ok": false, "error": { "code": "asleep", "message": "" } });
            }
            match far.call(op, args) {
                Ok(result) => json!({ "ok": true, "result": result }),
                Err(refusal) => json!({
                    "ok": false,
                    "error": { "code": refusal.code, "message": refusal.message },
                }),
            }
        })
        .await;
        stand_in.server(PERSON);
        crate::server_api::account_changed(&stand_in.base, Some(PERSON));
        let mut kinds = Kinds::new();
        crate::files::jobs::register(&mut kinds);
        let queue = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 2).unwrap();
        queue.start().unwrap();
        Self {
            stand_in,
            desk,
            asleep,
            saves,
            queue,
            _dir: dir,
            root,
            _on: on,
        }
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }

    fn has(&self, name: &str) -> bool {
        self.root.join(name).exists()
    }

    fn job(&self, op: TransferOp, from: bool, to: bool, sources: &[&str], dir: &str) -> BetweenJob {
        let end = |far: bool| {
            far.then(|| End {
                device: FAR.into(),
                name: "Studio Mac".into(),
            })
        };
        BetweenJob {
            op,
            window: Some(format!("window-{}", uuid::Uuid::new_v4())),
            from: end(from),
            to: end(to),
            sources: sources.iter().map(|source| (*source).to_owned()).collect(),
            dir: self.root.join(dir).display().to_string(),
            answers: HashMap::new(),
            agent: None,
            leaves: false,
            admits: None,
            server: Some(self.stand_in.server(PERSON)),
        }
    }

    async fn ends(&self, job: BetweenJob) -> Outcome {
        let id = self.queue.dispatch(job).unwrap();
        tokio::time::timeout(Duration::from_secs(60), self.queue.wait(id))
            .await
            .expect("it ends")
    }

    async fn carried(&self, job: BetweenJob) -> Carried {
        match self.ends(job).await {
            Outcome::Completed(value) => serde_json::from_value(value).unwrap(),
            other => panic!("it ended {other:?}"),
        }
    }

    fn asked(&self, op: &str) -> Vec<Value> {
        self.stand_in
            .asked()
            .into_iter()
            .filter(|(name, _)| name == op)
            .map(|(_, args)| args)
            .collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        crate::server_api::account_changed(&self.stand_in.base, None);
    }
}

async fn step(window: &str, undoing: bool) -> Result<undo::UndoState, String> {
    let window = window.to_owned();
    tokio::task::spawn_blocking(move || undo::step(&window, undoing))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_comes_here_and_goes_there_and_can_be_undone() {
    let world = World::new().await;
    let far = world.write("there/plan.txt", "far words");
    world.write("there/Work/deep/a.txt", "a");
    let folder = world.root.join("there/Work").display().to_string();
    let job = world.job(TransferOp::Copy, true, false, &[&far, &folder], "here");
    let window = job.window.clone().unwrap();
    let carried = world.carried(job).await;
    assert_eq!(carried.done, [far.clone(), folder]);
    assert_eq!(carried.result.created.len(), 2);
    assert_eq!(world.read("here/plan.txt"), "far words");
    assert_eq!(world.read("here/Work/deep/a.txt"), "a");
    assert_eq!(
        undo::state_of(&window).undo.as_deref(),
        Some("Undo Copy"),
        "a copy from another computer is undone like one made here"
    );
    step(&window, true).await.unwrap();
    assert!(names(&world.root.join("here")).is_empty());
    assert!(world.has("there/plan.txt"));

    let near = world.write("here/note.txt", "near words");
    let job = world.job(TransferOp::Copy, false, true, &[&near], "there");
    let window = job.window.clone().unwrap();
    world.carried(job).await;
    assert_eq!(world.read("there/note.txt"), "near words");
    step(&window, true).await.unwrap();
    assert!(!world.has("there/note.txt") && world.has("here/note.txt"));
    step(&window, false).await.unwrap();
    assert_eq!(world.read("there/note.txt"), "near words");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_trashes_the_original_only_once_its_copy_is_there() {
    let world = World::new().await;
    let far = world.write("there/a.txt", "words");
    let job = world.job(TransferOp::Move, true, false, &[&far], "here");
    let window = job.window.clone().unwrap();
    world.carried(job).await;
    assert!(world.has("here/a.txt") && !world.has("there/a.txt"));
    let asked: Vec<String> = world
        .stand_in
        .asked()
        .into_iter()
        .map(|(op, _)| op)
        .collect();
    assert_eq!(asked.first().map(String::as_str), Some("files.marks"));
    assert_eq!(world.asked("files.trash").len(), 1);
    step(&window, true).await.unwrap();
    assert!(!world.has("here/a.txt") && world.has("there/a.txt"));

    // A name that is taken and stays leaves the original where it is.
    world.write("here/a.txt", "other words");
    let mut job = world.job(TransferOp::Move, true, false, &[&far], "here");
    job.answers.insert(far.clone(), Resolution::Skip);
    let carried = world.carried(job).await;
    assert!(carried.done.is_empty() && carried.result.failed.is_empty());
    assert_eq!(world.read("here/a.txt"), "other words");
    assert_eq!(world.read("there/a.txt"), "words");
    assert_eq!(world.asked("files.trash").len(), 1);

    // Nobody was asked about it, so the copy gets a name of its own.
    let near = world.write("here/a.txt", "near words");
    let job = world.job(TransferOp::Move, false, true, &[&near], "there");
    let carried = world.carried(job).await;
    assert_eq!(world.read("there/a.txt"), "words");
    assert_eq!(world.read("there/a 2.txt"), "near words");
    assert!(carried.result.created[0].ends_with("a 2.txt"));
    assert!(!world.has("here/a.txt"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_leaves_an_original_that_somebody_saved_meanwhile() {
    let world = World::new().await;
    let far = world.write("there/plans/a.txt", "words");
    let folder = world.root.join("there/plans").display().to_string();
    *world.saves.lock().unwrap() = Some(("files.trash", far));
    let job = world.job(TransferOp::Move, true, false, &[&folder], "here");
    let carried = world.carried(job).await;
    assert_eq!(world.read("here/plans/a.txt"), "words");
    assert_eq!(world.read("there/plans/a.txt"), "newer words");
    let failed = &carried.result.failed;
    assert_eq!(failed.len(), 1);
    assert!(failed[0].error.contains("changed"), "{}", failed[0].error);
}

/// Deletes one test file from the tests' own Trash, as emptying it would.
fn emptied(stem: &str) {
    let trash = std::env::temp_dir().join(format!("misty-test-trash-{}", std::process::id()));
    let held = names(&trash);
    let name = held.iter().find(|name| name.contains(stem)).unwrap();
    std::fs::remove_file(trash.join(name)).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_never_takes_a_copy_whose_original_is_not_back() {
    let world = World::new().await;
    let stem = format!("gone-{}", uuid::Uuid::new_v4().simple());
    let name = format!("{stem}.txt");
    let far = world.write(&format!("there/{name}"), "words");
    let job = world.job(TransferOp::Move, true, false, &[&far], "here");
    let window = job.window.clone().unwrap();
    world.carried(job).await;
    // Out of reach, so it can be tried again.
    world.asleep.store(true, Ordering::SeqCst);
    assert!(step(&window, true).await.is_err());
    assert!(world.has(&format!("here/{name}")));
    world.asleep.store(false, Ordering::SeqCst);

    emptied(&stem);
    assert!(step(&window, true).await.is_err());
    assert!(world.has(&format!("here/{name}")));
    // Nothing is left to undo, and the only copy stays.
    let _ = step(&window, true).await;
    assert!(world.has(&format!("here/{name}")));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_fails_there_is_said_here_and_the_rest_goes_on() {
    let world = World::new().await;
    let gone = world.root.join("there/gone.txt").display().to_string();
    let file = world.write("there/a.txt", "words");
    let job = world.job(TransferOp::Move, true, false, &[&gone, &file], "here");
    let carried = world.carried(job).await;
    assert_eq!(carried.done, [file]);
    assert_eq!(carried.result.failed.len(), 1);
    assert_eq!(carried.result.failed[0].path, gone);

    let near = world.write("here/b.txt", "words");
    let job = world.job(TransferOp::Move, false, true, &[&near], "there/none");
    let carried = world.carried(job).await;
    assert_eq!(carried.result.failed.len(), 1);
    assert!(world.has("here/b.txt"), "the original stays");
    assert!(!world.has("there/none"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_that_is_asleep_ends_it_with_its_sentence() {
    let world = World::new().await;
    let far = world.write("there/a.txt", "words");
    world.asleep.store(true, Ordering::SeqCst);
    let job = world.job(TransferOp::Copy, true, false, &[&far], "here");
    match world.ends(job).await {
        Outcome::Failed(why) => assert_eq!(why, "Studio Mac is asleep or offline."),
        other => panic!("it ended {other:?}"),
    }
    assert!(names(&world.root.join("here")).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_leaves_nothing_half_made_on_either_side() {
    let world = World::new().await;
    // Several parts, so that there is time to stop it.
    let near = world.write("here/film.mov", &"x".repeat(60 * 1024 * 1024));
    let job = world.job(TransferOp::Move, false, true, &[&near], "there");
    let id = world.queue.dispatch(job).unwrap();
    while world.asked("files.receive").is_empty() {
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    world.queue.cancel(id).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(30), world.queue.wait(id)).await;
    assert!(matches!(ended, Ok(Outcome::Cancelled)));
    for _ in 0..500 {
        if names(&world.root.join("there")).is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(names(&world.root.join("there")).is_empty());
    assert!(world.has("here/film.mov"));
    assert!(world.asked("files.trash").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn within_one_other_computer_it_does_the_work_itself() {
    let world = World::new().await;
    let file = world.write("there/a.txt", "words");
    std::fs::create_dir_all(world.root.join("there/into")).unwrap();
    let job = world.job(TransferOp::Move, true, true, &[&file], "there/into");
    let window = job.window.clone().unwrap();
    let carried = world.carried(job).await;
    assert_eq!(carried.done, [file]);
    assert!(world.has("there/into/a.txt") && !world.has("there/a.txt"));
    assert!(world.asked("files.send").is_empty());
    assert_eq!(world.asked("files.transfer").len(), 1);
    step(&window, true).await.unwrap();
    assert!(world.has("there/a.txt") && !world.has("there/into/a.txt"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_copies_only_from_a_folder_lent_to_it_there() {
    let world = World::new().await;
    let file = world.write("there/lent/a.txt", "words");
    let agents = |world: &World| {
        let mut job = world.job(TransferOp::Copy, true, false, &[&file], "here");
        job.window = None;
        job.agent = Some("scout".into());
        job.admits = Some(Arc::new(|_, _| Ok(())));
        job
    };
    let carried = world.carried(agents(&world)).await;
    let refused = &carried.result.failed[0].error;
    let lent = world.root.join("there/lent");
    assert_eq!(
        super::super::agents::lacking(refused).map(|(folder, _)| folder),
        Some(lent.clone())
    );
    assert!(!world.has("here/a.txt"));

    lend(&world.desk.store, "scout", &lent, false).unwrap();
    let carried = world.carried(agents(&world)).await;
    assert_eq!(carried.done, [file.clone()]);
    assert!(world.has("here/a.txt"));
    assert!(world
        .asked("files.send")
        .iter()
        .all(|args| args["agent"] == "scout"));
}
