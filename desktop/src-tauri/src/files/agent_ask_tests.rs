use std::sync::Arc;

use serde_json::{json, Value};
use tauri::test::{mock_app, MockRuntime};
use tauri::{App, Listener};

use super::*;
use crate::files::agent_access::refusals;
use crate::files::agent_authorize::{within, Kept as KeptAt};
use crate::files::agent_paths::{admit, tools};

struct Desk {
    _dir: tempfile::TempDir,
    root: PathBuf,
    store: Store,
    app: App<MockRuntime>,
    asker: Asker,
}

/// Its own account, so that tests beside each other never see each other's questions.
fn desk() -> Desk {
    let dir = tempfile::Builder::new()
        .prefix("misty-ask-")
        .tempdir()
        .unwrap();
    let root = ::files::resolve_real_path(dir.path()).unwrap();
    let store = Store::at(root.join("data/misty.db"));
    store.connect().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    Desk {
        _dir: dir,
        root,
        store,
        app: mock_app(),
        asker: Asker {
            account: format!("ana-{id}"),
            agent: "scout".into(),
            chat: "chat-1".into(),
            run: format!("run-{id}"),
            family: format!("run-{id}"),
            op: "files.read".into(),
        },
    }
}

impl Desk {
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    async fn ask_as(&self, asker: &Asker, folder: &Path, access: Access) -> Result<(), String> {
        let app = self.app.handle();
        ask_for(app, &self.store, asker, true, None, None, folder, access).await
    }

    async fn ask(&self, folder: &Path, access: Access) -> Result<(), String> {
        self.ask_as(&self.asker, folder, access).await
    }

    async fn shows(&self) -> Question {
        loop {
            if let Some(question) = showing(&self.asker.account) {
                return question;
            }
            tokio::task::yield_now().await;
        }
    }

    async fn say(&self, said: Answer) -> Result<(), String> {
        let id = self.shows().await.id;
        self.say_to(&id, said).await
    }

    async fn say_to(&self, id: &str, said: Answer) -> Result<(), String> {
        answer(
            self.app.handle(),
            &self.store,
            &self.asker.account,
            id,
            said,
        )
        .await
    }

    fn own(&self) -> usize {
        open()
            .iter()
            .filter(|open| open.about.account == self.asker.account)
            .count()
    }

    fn waiting(&self) -> usize {
        open()
            .iter()
            .filter(|open| open.about.account == self.asker.account)
            .map(|open| open.waiters.len())
            .sum()
    }

    fn noted(&self) -> Vec<(String, String)> {
        let connection = self.store.connect().unwrap();
        let mut rows = connection
            .prepare("SELECT result, path FROM agent_file_audit ORDER BY id")
            .unwrap();
        let found = rows
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        found.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn results(&self) -> Vec<String> {
        self.noted().into_iter().map(|(result, _)| result).collect()
    }

    fn caller(&self) -> AgentCaller {
        AgentCaller {
            kept: KeptAt::Store(self.store.clone()),
            agent: self.asker.agent.clone(),
            chat: self.asker.chat.clone(),
            run: self.asker.run.clone(),
            op: "files.read".into(),
        }
    }
}

#[tokio::test]
async fn a_yes_is_remembered_for_that_access_only() {
    let desk = desk();
    let folder = desk.folder("budget");
    let (asked, said) = tokio::join!(desk.ask(&folder, Access::Read), desk.say(Answer::Allow));
    assert_eq!((asked, said), (Ok(()), Ok(())));
    assert_eq!(desk.own(), 0);
    assert_eq!(desk.results(), ["asked", "allowed"]);
    assert_eq!(desk.noted()[0].1, folder.to_string_lossy());

    // Read again without a question, and a change is a question of its own.
    assert_eq!(desk.ask(&folder.join("x"), Access::Read).await, Ok(()));
    let (asked, question) = tokio::join!(desk.ask(&folder, Access::Write), async {
        let question = desk.shows().await;
        desk.say(Answer::Deny).await.unwrap();
        question
    });
    assert!(question.change);
    assert!(asked.unwrap_err().contains("may not change files in"));
}

#[tokio::test]
async fn a_no_is_remembered_and_never_asked_again() {
    let desk = desk();
    let folder = desk.folder("budget");
    let (asked, _) = tokio::join!(desk.ask(&folder, Access::Read), desk.say(Answer::Deny));
    assert!(asked.is_err());
    assert_eq!(desk.results(), ["asked", "refused"]);

    for access in [Access::Read, Access::Write] {
        let again = desk.ask(&desk.folder("budget/deep"), access).await;
        assert!(again.unwrap_err().contains("aren't asked again"));
    }
    assert_eq!(desk.results().len(), 2);
}

#[tokio::test]
async fn only_this_time_is_never_written_down() {
    let desk = desk();
    let folder = desk.folder("budget");
    let (asked, _) = tokio::join!(desk.ask(&folder, Access::Write), desk.say(Answer::Once));
    assert_eq!(asked, Ok(()));
    let connection = desk.store.connect().unwrap();
    assert!(crate::agents::file_grants::live_on(&connection, "scout")
        .unwrap()
        .is_empty());
    assert_eq!(desk.ask(&folder, Access::Read).await, Ok(()));

    run_over(&desk.asker.run);
    let (asked, _) = tokio::join!(desk.ask(&folder, Access::Read), desk.say(Answer::Deny));
    assert!(asked.is_err());
}

#[tokio::test(start_paused = true)]
async fn no_answer_in_time_is_not_a_no() {
    let desk = desk();
    let folder = desk.folder("budget");
    assert_eq!(desk.ask(&folder, Access::Read).await, Err(AWAY.into()));
    assert_eq!(desk.own(), 0);
    let connection = desk.store.connect().unwrap();
    assert!(refusals(&connection, "scout", None).unwrap().is_empty());
    let (asked, _) = tokio::join!(desk.ask(&folder, Access::Read), desk.say(Answer::Allow));
    assert_eq!(asked, Ok(()));
}

#[tokio::test]
async fn without_a_window_of_its_owner_a_run_is_told_at_once() {
    let desk = desk();
    let folder = desk.folder("budget");
    let app = desk.app.handle();
    let asked = ask_for(
        app,
        &desk.store,
        &desk.asker,
        false,
        None,
        None,
        &folder,
        Access::Read,
    );
    assert_eq!(asked.await, Err(AWAY.into()));
    assert!(desk.results().is_empty());
}

#[tokio::test]
async fn two_calls_that_race_share_one_question() {
    let desk = desk();
    let folder = desk.folder("budget");
    let other = Asker {
        run: format!("{}-2", desk.asker.run),
        ..desk.asker.clone()
    };
    let (first, second, _) = tokio::join!(
        desk.ask(&folder, Access::Read),
        desk.ask_as(&other, &folder, Access::Read),
        async {
            while desk.waiting() < 2 {
                tokio::task::yield_now().await;
            }
            assert_eq!(desk.own(), 1);
            desk.say(Answer::Once).await.unwrap();
        },
    );
    assert_eq!((first, second), (Ok(()), Ok(())));
    assert_eq!(desk.results(), ["asked", "allowed"]);
    // Each run got it for itself.
    assert_eq!(desk.ask_as(&other, &folder, Access::Read).await, Ok(()));
    run_over(&desk.asker.run);
    assert_eq!(desk.ask_as(&other, &folder, Access::Read).await, Ok(()));
    run_over(&other.run);
}

#[tokio::test]
async fn an_answer_counts_once() {
    let desk = desk();
    let folder = desk.folder("budget");
    let (asked, (first, second)) = tokio::join!(desk.ask(&folder, Access::Read), async {
        let id = desk.shows().await.id;
        tokio::join!(
            desk.say_to(&id, Answer::Deny),
            desk.say_to(&id, Answer::Allow)
        )
    });
    assert!(asked.is_err());
    assert_eq!(first, Ok(()));
    assert_eq!(second, Err(NOT_OPEN.into()));
}

#[tokio::test]
async fn questions_wait_for_each_other() {
    let desk = desk();
    let (a, b) = (desk.folder("a"), desk.folder("b"));
    let (first, second, _) = tokio::join!(
        desk.ask(&a, Access::Read),
        desk.ask(&b, Access::Read),
        async {
            while desk.own() < 2 {
                tokio::task::yield_now().await;
            }
            let shown = desk.shows().await;
            assert_eq!(shown.path, a.to_string_lossy());
            let hidden = open()
                .iter()
                .find(|open| open.about.folder == b)
                .map(|open| open.question.id.clone())
                .unwrap();
            // One that doesn't show can't be answered.
            assert!(desk.say_to(&hidden, Answer::Allow).await.is_err());
            desk.say(Answer::Allow).await.unwrap();
            assert_eq!(desk.shows().await.path, b.to_string_lossy());
            desk.say(Answer::Deny).await.unwrap();
        },
    );
    assert_eq!(first, Ok(()));
    assert!(second.is_err());
}

#[tokio::test]
async fn a_stopped_run_closes_its_question_and_the_next_one_shows() {
    let desk = desk();
    let (a, b) = (desk.folder("a"), desk.folder("b"));
    let other = Asker {
        run: format!("{}-2", desk.asker.run),
        ..desk.asker.clone()
    };
    let (first, second, _) = tokio::join!(
        desk.ask(&a, Access::Read),
        desk.ask_as(&other, &b, Access::Read),
        async {
            while desk.own() < 2 {
                tokio::task::yield_now().await;
            }
            run_over(&desk.asker.run);
            while desk.own() > 1 {
                tokio::task::yield_now().await;
            }
            assert_eq!(desk.shows().await.path, b.to_string_lossy());
            desk.say(Answer::Allow).await.unwrap();
        },
    );
    assert_eq!(first, Err(STOPPED.into()));
    assert_eq!(second, Ok(()));
}

#[tokio::test]
async fn a_call_that_is_dropped_closes_its_question() {
    let desk = desk();
    let folder = desk.folder("a");
    let id = tokio::select! {
        _ = desk.ask(&folder, Access::Read) => unreachable!(),
        question = desk.shows() => question.id,
    };
    assert_eq!(desk.own(), 0);
    assert_eq!(desk.say_to(&id, Answer::Allow).await, Err(NOT_OPEN.into()));
    assert_eq!(desk.results(), ["asked"]);
}

#[tokio::test]
async fn only_a_window_of_the_run_s_own_account_answers() {
    let desk = desk();
    let folder = desk.folder("a");
    let (asked, _) = tokio::join!(desk.ask(&folder, Access::Read), async {
        let id = desk.shows().await.id;
        for account in ["ben", ""] {
            let said = answer(desk.app.handle(), &desk.store, account, &id, Answer::Allow);
            assert_eq!(said.await, Err(NOT_OPEN.into()));
        }
        assert!(showing("ben").is_none());
        desk.say(Answer::Deny).await.unwrap();
    });
    assert!(asked.is_err());
}

#[tokio::test]
async fn screen_control_stops_while_a_question_shows() {
    let desk = desk();
    let folder = desk.folder("a");
    let _ = tokio::join!(desk.ask(&folder, Access::Read), async {
        desk.shows().await;
        assert!(hands_off().is_err());
        desk.say(Answer::Deny).await.unwrap();
    });
}

#[tokio::test]
async fn a_folder_renamed_or_swapped_while_asked_is_not_opened() {
    let desk = desk();
    let (a, b, secret) = (desk.folder("a"), desk.folder("b"), desk.folder("secret"));
    let (asked, said) = tokio::join!(desk.ask(&a, Access::Read), async {
        desk.shows().await;
        std::fs::rename(&a, desk.root.join("a2")).unwrap();
        desk.say(Answer::Allow).await
    });
    assert_eq!((asked, said), (Err(MOVED.into()), Err(MOVED.into())));

    let (asked, said) = tokio::join!(desk.ask(&b, Access::Read), async {
        desk.shows().await;
        std::fs::remove_dir(&b).unwrap();
        std::os::unix::fs::symlink(&secret, &b).unwrap();
        desk.say(Answer::Once).await
    });
    assert_eq!((asked, said), (Err(MOVED.into()), Err(MOVED.into())));
    assert!(
        crate::agents::file_grants::live_on(&desk.store.connect().unwrap(), "scout")
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn the_question_reaches_only_the_owner_s_windows() {
    let desk = desk();
    let number = u32::from_str_radix(&desk.asker.run[4..11], 16).unwrap() + 10_000;
    windows::note_window(&format!("window-{number}"), &desk.asker.account);
    let heard: Arc<Mutex<Vec<Value>>> = Arc::default();
    let keep = heard.clone();
    desk.app.handle().listen_any(ASKED, move |event| {
        keep.lock()
            .unwrap()
            .push(serde_json::from_str(event.payload()).unwrap());
    });
    let folder = desk.folder("Budget");
    let _ = tokio::join!(desk.ask(&folder, Access::Write), desk.say(Answer::Deny));
    let heard = heard.lock().unwrap();
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0]["agentId"], "scout");
    assert_eq!(heard[0]["change"], true);
    assert_eq!(heard[0]["once"], true);
    assert_eq!(heard[0]["path"], folder.to_string_lossy().as_ref());
    assert!(heard[0]["place"].as_str().unwrap().ends_with("Budget"));
}

#[tokio::test]
async fn a_folder_on_another_computer_is_kept_there() {
    let desk = desk();
    let studio = Device {
        id: "d2".into(),
        name: "Studio".into(),
    };
    let ask = |folder: &'static str| {
        ask_for(
            desk.app.handle(),
            &desk.store,
            &desk.asker,
            true,
            None,
            Some(studio.clone()),
            Path::new(folder),
            Access::Read,
        )
    };
    assert!(ask("/Users/ana/Budget")
        .await
        .unwrap_err()
        .contains("on Studio yet"));

    static SENT: Mutex<Vec<(String, PathBuf, bool)>> = Mutex::new(Vec::new());
    keep_elsewhere_with(|kept| {
        assert_eq!(kept.agent, "scout");
        SENT.lock()
            .unwrap()
            .push((kept.computer.id, kept.folder, kept.change));
        Box::pin(async { Ok(()) })
    });
    let (asked, question) = tokio::join!(ask("/Users/ana/Budget"), async {
        let question = desk.shows().await;
        desk.say(Answer::Allow).await.unwrap();
        question
    });
    assert_eq!(asked, Ok(()));
    assert_eq!(question.computer.as_deref(), Some("Studio"));
    assert!(!question.once);
    assert_eq!(
        *SENT.lock().unwrap(),
        [("d2".to_owned(), PathBuf::from("/Users/ana/Budget"), false)]
    );

    // A whole disk or a home folder there is refused without asking.
    for wide in ["/", "/Users/ana", "/Users/ana/Budget/.."] {
        assert!(ask(wide).await.is_err(), "{wide}");
    }

    // A no stays on this computer, which is the one that asks.
    let (asked, _) = tokio::join!(ask("/Users/ana/Notes"), desk.say(Answer::Deny));
    assert!(asked.is_err());
    assert!(ask("/Users/ana/Notes/deep").await.is_err());
}

#[test]
fn what_an_agent_names_can_t_change_how_the_question_reads() {
    let shown = shown(Path::new("/a/b\u{202e}txt.\n\u{2066}c\u{61c}\u{3164}"));
    assert_eq!(shown, "/a/b\u{fffd}txt.\u{fffd}\u{fffd}c\u{fffd}\u{fffd}");
}

fn given(desk: &Desk, folder: &Path) -> String {
    agent_access::allow(
        &desk.store.connect().unwrap(),
        "scout",
        folder,
        Access::Write,
    )
    .unwrap()
    .id
}

fn take_back(desk: &Desk, id: &str) {
    let connection = desk.store.connect().unwrap();
    crate::agents::file_grants::revoke_on(&connection, id, 1).unwrap();
}

#[test]
fn a_folder_taken_back_in_the_middle_of_a_call_is_closed_at_the_next_item() {
    let desk = desk();
    let folder = desk.folder("given");
    let id = given(&desk, &folder);
    let path = folder.join("a.txt").to_string_lossy().into_owned();
    std::fs::write(&path, "a").unwrap();
    within(desk.caller(), || {
        assert!(admit(&path, Access::Write).is_ok());
        take_back(&desk, &id);
        assert!(admit(&path, Access::Write).is_err());
    });
    // What was read before that isn't handed over either.
    let input = json!({ "path": path });
    assert!(still_allowed(&desk.caller(), "files.read", &input).is_err());
    assert_eq!(desk.results(), ["ok", "denied", "denied"]);
}

#[test]
fn listing_and_searching_go_past_a_closed_folder() {
    let desk = desk();
    let folder = desk.folder("given");
    let shut = desk.folder("given/shut");
    std::fs::write(folder.join("a.txt"), "quokka").unwrap();
    std::fs::write(shut.join("b.txt"), "quokka").unwrap();
    ::files::allow_shared_folder(&folder, Access::Write);
    given(&desk, &folder);
    let connection = desk.store.connect().unwrap();
    agent_access::refuse(&connection, "scout", None, &shut, Access::Read).unwrap();
    for name in ["shut", "renamed"] {
        let now = folder.join(name);
        if name == "renamed" {
            std::fs::rename(&shut, &now).unwrap();
        }
        within(desk.caller(), || {
            for (tool, input) in [
                ("files.list", json!({ "path": folder })),
                ("files.search", json!({ "folder": folder, "query": "b" })),
                (
                    "files.glob",
                    json!({ "path": folder, "pattern": "**/*.txt" }),
                ),
                ("files.grep", json!({ "path": folder, "pattern": "quokka" })),
                (
                    "files.search_content",
                    json!({ "folder": folder, "query": "quokka" }),
                ),
            ] {
                let found = tools::read_for_test(tool, &input).unwrap().to_string();
                assert!(!found.contains("b.txt"), "{tool}: {found}");
                assert!(!found.contains(&format!("given/{name}")), "{tool}: {found}");
            }
            assert!(admit(&now.join("b.txt").to_string_lossy(), Access::Read).is_err());
        });
    }
}

#[tokio::test]
async fn a_call_nobody_is_there_for_is_refused_and_noted() {
    let desk = desk();
    let folder = desk.folder("budget");
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    let input = json!({ "path": folder.join("a.txt") });
    assert!(ready(&desk.caller(), "files.read", &input).await.is_err());
    given(&desk, &folder);
    assert_eq!(ready(&desk.caller(), "files.read", &input).await, Ok(()));
    assert_eq!(desk.results(), ["denied"]);
}

#[tokio::test]
async fn a_window_that_opens_later_is_shown_what_waits() {
    let desk = desk();
    let window =
        tauri::WebviewWindowBuilder::new(desk.app.handle(), "late", tauri::WebviewUrl::default())
            .build()
            .unwrap();
    let webview: &Webview<MockRuntime> = window.as_ref();
    let heard: Arc<Mutex<usize>> = Arc::default();
    let count = heard.clone();
    window.listen(ASKED, move |_| *count.lock().unwrap() += 1);
    let folder = desk.folder("a");
    let _ = tokio::join!(desk.ask(&folder, Access::Read), async {
        desk.shows().await;
        show_in(webview, "someone else");
        show_in(webview, "");
        assert_eq!(*heard.lock().unwrap(), 0);
        show_in(webview, &desk.asker.account);
        assert_eq!(*heard.lock().unwrap(), 1);
        desk.say(Answer::Deny).await.unwrap();
    });
    show_in(webview, &desk.asker.account);
    assert_eq!(*heard.lock().unwrap(), 1);
}

#[tokio::test]
async fn after_a_few_noes_a_run_and_its_workers_ask_no_more() {
    let desk = desk();
    let worker = Asker {
        run: format!("{}-worker", desk.asker.run),
        ..desk.asker.clone()
    };
    for n in 0..NOES_MOST {
        let folder = desk.folder(&format!("no-{n}"));
        let asker = if n == 0 { &worker } else { &desk.asker };
        let (asked, _) = tokio::join!(
            desk.ask_as(asker, &folder, Access::Read),
            desk.say(Answer::Deny)
        );
        assert!(asked.unwrap_err().contains("may not read files in"));
    }
    let next = desk.folder("next");
    assert_eq!(desk.ask(&next, Access::Read).await, Err(ENOUGH.into()));
    assert_eq!(
        desk.ask_as(&worker, &next, Access::Read).await,
        Err(ENOUGH.into())
    );
    // None of that is a no to the folder, and another run may ask about it.
    let other = Asker {
        run: format!("{}-other", desk.asker.run),
        family: format!("{}-other", desk.asker.run),
        ..desk.asker.clone()
    };
    let (asked, _) = tokio::join!(
        desk.ask_as(&other, &next, Access::Read),
        desk.say(Answer::Once)
    );
    assert_eq!(asked, Ok(()));
    run_over(&other.run);

    // The next message is a new run, so it starts over.
    run_over(&desk.asker.run);
    let (asked, _) = tokio::join!(desk.ask(&next, Access::Read), desk.say(Answer::Allow));
    assert_eq!(asked, Ok(()));
}

#[tokio::test]
async fn the_last_no_lets_go_of_the_questions_still_in_line() {
    let desk = desk();
    let folders: Vec<PathBuf> = (0..=NOES_MOST)
        .map(|n| desk.folder(&format!("f{n}")))
        .collect();
    let asks = folders.iter().map(|folder| desk.ask(folder, Access::Read));
    let (asked, ()) = tokio::join!(futures_util::future::join_all(asks), async {
        while desk.own() <= NOES_MOST {
            tokio::task::yield_now().await;
        }
        for _ in 0..NOES_MOST {
            desk.say(Answer::Deny).await.unwrap();
        }
    });
    assert_eq!(asked[NOES_MOST], Err(ENOUGH.into()));
    assert_eq!(desk.own(), 0);
    assert!(showing(&desk.asker.account).is_none());
}

#[tokio::test(start_paused = true)]
async fn questions_nobody_answers_stop_until_someone_is_there() {
    let desk = desk();
    let (folder, other) = (desk.folder("budget"), desk.folder("other"));
    assert_eq!(desk.ask(&folder, Access::Read).await, Err(AWAY.into()));
    // An answer shows that the person is there, so what went unanswered no longer counts.
    let (asked, _) = tokio::join!(desk.ask(&other, Access::Read), desk.say(Answer::Allow));
    assert_eq!(asked, Ok(()));
    for _ in 0..UNHEARD_MOST {
        assert_eq!(desk.ask(&folder, Access::Read).await, Err(AWAY.into()));
    }
    let asked = desk.results().len();
    assert_eq!(desk.ask(&folder, Access::Read).await, Err(AWAY.into()));
    assert_eq!(desk.results().len(), asked, "nothing was asked");
    run_over(&desk.asker.run);
}
