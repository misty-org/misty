use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;

use super::*;

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn said(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

struct Probe {
    name: &'static str,
    log: Log,
}

impl Retire for Probe {
    fn retire(self, cleanup: Vec<PathBuf>) {
        self.log
            .0
            .lock()
            .unwrap()
            .push(format!("retire {} {}", self.name, cleanup.len()));
    }
    fn kill_now(self, cleanup: Vec<PathBuf>) {
        self.log
            .0
            .lock()
            .unwrap()
            .push(format!("kill {} {}", self.name, cleanup.len()));
    }
}

fn pool() -> &'static Pool<Probe> {
    Box::leak(Box::new(Pool::new()))
}

async fn run_timers() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

fn warm(name: &'static str, log: &Log) -> Warm<Probe> {
    Warm {
        item: Probe {
            name,
            log: log.clone(),
        },
        token: None,
        cleanup: Vec::new(),
    }
}

#[tokio::test]
async fn a_parked_session_is_taken_back_only_with_the_same_settings() {
    let (pool, log) = (pool(), Log::default());
    pool.park("k".into(), PathBuf::from("/w"), 7, warm("a", &log));
    let taken = pool.take("k", 7).expect("the same settings take it back");
    assert_eq!(taken.item.name, "a");
    assert!(pool.take("k", 7).is_none(), "taken once");
    assert!(log.said().is_empty());

    pool.park("k".into(), PathBuf::from("/w"), 7, warm("b", &log));
    assert!(pool.take("k", 8).is_none(), "other settings start afresh");
    assert_eq!(log.said(), ["retire b 0"]);
    assert!(pool.take("k", 7).is_none(), "the mismatched one is gone");
    assert!(pool.take("other", 7).is_none());
}

#[tokio::test]
async fn parking_the_same_session_again_retires_the_older_one() {
    let (pool, log) = (pool(), Log::default());
    pool.park("k".into(), PathBuf::from("/w"), 1, warm("old", &log));
    pool.park("k".into(), PathBuf::from("/w"), 1, warm("new", &log));
    assert_eq!(log.said(), ["retire old 0"]);
    assert_eq!(pool.take("k", 1).unwrap().item.name, "new");
}

#[tokio::test(start_paused = true)]
async fn past_the_limit_the_oldest_is_retired_first() {
    let (pool, log) = (pool(), Log::default());
    let names = ["s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7"];
    for name in names {
        pool.park(name.into(), PathBuf::from("/w"), 1, warm(name, &log));
        tokio::time::advance(Duration::from_millis(5)).await;
    }
    let over = names.len() - WARM_MAX;
    let expected: Vec<String> = names[..over]
        .iter()
        .map(|name| format!("retire {name} 0"))
        .collect();
    assert_eq!(log.said(), expected);
    for name in &names[over..] {
        assert!(pool.take(name, 1).is_some(), "{name} is still warm");
    }
}

#[tokio::test(start_paused = true)]
async fn an_idle_session_is_retired_after_the_idle_time_unless_taken() {
    let (pool, log) = (pool(), Log::default());
    pool.park("idle".into(), PathBuf::from("/w"), 1, warm("idle", &log));
    pool.park("used".into(), PathBuf::from("/w"), 1, warm("used", &log));
    run_timers().await;
    tokio::time::advance(WARM_IDLE - Duration::from_secs(1)).await;
    run_timers().await;
    assert!(log.said().is_empty());
    let used = pool
        .take("used", 1)
        .expect("still warm before the idle time");
    tokio::time::advance(Duration::from_secs(2)).await;
    run_timers().await;
    assert_eq!(log.said(), ["retire idle 0"]);
    assert!(pool.take("idle", 1).is_none());
    drop(used);
}

#[tokio::test(start_paused = true)]
async fn a_reparked_session_keeps_its_own_idle_clock() {
    let (pool, log) = (pool(), Log::default());
    pool.park("k".into(), PathBuf::from("/w"), 1, warm("first", &log));
    run_timers().await;
    tokio::time::advance(WARM_IDLE / 2).await;
    let first = pool.take("k", 1).unwrap();
    pool.park("k".into(), PathBuf::from("/w"), 1, first);
    run_timers().await;
    tokio::time::advance(WARM_IDLE / 2 + Duration::from_secs(1)).await;
    run_timers().await;
    assert!(
        log.said().is_empty(),
        "the first park's timer finds it re-parked"
    );
    assert!(pool.take("k", 1).is_some());
}

#[tokio::test(start_paused = true)]
async fn a_reparked_session_is_retired_on_its_own_idle_time() {
    let (pool, log) = (pool(), Log::default());
    pool.park("k".into(), PathBuf::from("/w"), 1, warm("again", &log));
    run_timers().await;
    tokio::time::advance(WARM_IDLE / 2).await;
    let again = pool.take("k", 1).unwrap();
    pool.park("k".into(), PathBuf::from("/w"), 1, again);
    run_timers().await;
    tokio::time::advance(WARM_IDLE).await;
    run_timers().await;
    assert_eq!(log.said(), ["retire again 0"]);
}

#[tokio::test]
async fn retiring_a_folder_retires_only_the_sessions_working_there() {
    let (pool, log) = (pool(), Log::default());
    pool.park("a".into(), PathBuf::from("/one"), 1, warm("a", &log));
    pool.park("b".into(), PathBuf::from("/two"), 1, warm("b", &log));
    pool.park("c".into(), PathBuf::from("/one"), 1, warm("c", &log));
    pool.retire_in(Path::new("/one"));
    let mut said = log.said();
    said.sort();
    assert_eq!(said, ["retire a 0", "retire c 0"]);
    assert!(pool.take("b", 1).is_some());
    assert!(pool.take("a", 1).is_none());
}

#[tokio::test]
async fn kill_all_kills_every_session_at_once_with_its_files() {
    let (pool, log) = (pool(), Log::default());
    let mut held = warm("a", &log);
    held.cleanup = vec![PathBuf::from("/x"), PathBuf::from("/y")];
    pool.park("a".into(), PathBuf::from("/w"), 1, held);
    pool.park("b".into(), PathBuf::from("/w"), 1, warm("b", &log));
    pool.kill_all();
    let mut said = log.said();
    said.sort();
    assert_eq!(said, ["kill a 2", "kill b 0"]);
    assert!(pool.take("a", 1).is_none());
}

#[test]
fn a_warm_session_s_token_follows_its_run_and_is_dropped_when_it_retires() {
    let log = Log::default();
    let token = format!("warm-token-{}", uuid::Uuid::new_v4().simple());
    super::super::mcp::rebind(&token, "warm-run-first");
    let mut held = warm("a", &log);
    held.token = Some(token.clone());
    held.hand_to("warm-run-second");
    assert_eq!(
        super::super::mcp::run_of(&token).as_deref(),
        Some("warm-run-second")
    );
    held.retire();
    assert_eq!(super::super::mcp::run_of(&token), None);
    assert_eq!(log.said(), ["retire a 0"]);
}

#[test]
fn an_intent_is_claimed_once() {
    intend("warm-intent-run", 42);
    assert_eq!(claim("warm-intent-run"), Some(42));
    assert_eq!(claim("warm-intent-run"), None);
}

#[test]
fn the_fingerprint_changes_with_whatever_a_warm_session_was_started_with() {
    let base = SendRequest::for_test("/w", "hi");
    let print = |req: &SendRequest| fingerprint("kimi", "/bin/kimi", req, 0, &[]);
    let same = print(&base);
    assert_eq!(same, print(&SendRequest::for_test("/w", "another prompt")));
    let changed = |change: &dyn Fn(&mut SendRequest)| {
        let mut req = base.clone();
        change(&mut req);
        print(&req)
    };
    assert_ne!(same, changed(&|req| req.model = Some("m".into())));
    assert_ne!(same, changed(&|req| req.effort = Some("high".into())));
    assert_ne!(same, changed(&|req| req.permission = Some("bypass".into())));
    assert_ne!(same, changed(&|req| req.workspace = "/other".into()));
    assert_ne!(
        same,
        changed(&|req| req.additional_dirs = vec!["/d".into()])
    );
    assert_ne!(
        same,
        changed(&|req| req.allowed_tools = Some(vec!["Bash".into()]))
    );
    assert_ne!(
        same,
        changed(&|req| req.mcp_servers = Some(json!({ "misty": { "url": "a" } })))
    );
    assert_eq!(
        changed(&|req| req.mcp_servers = Some(json!({ "a": { "url": "1" }, "b": {} }))),
        changed(&|req| req.mcp_servers = Some(json!({ "b": { "url": "2" }, "a": {} }))),
        "only which servers, not their tokens"
    );
    assert_ne!(same, fingerprint("kimi", "/bin/other", &base, 0, &[]));
    assert_ne!(same, fingerprint("agy", "/bin/kimi", &base, 0, &[]));
    assert_ne!(same, fingerprint("kimi", "/bin/kimi", &base, 1, &[]));
    assert_ne!(
        same,
        fingerprint("kimi", "/bin/kimi", &base, 0, &["--x".into()])
    );
    assert_ne!(key("kimi", "s"), key("kim", "is"));
}

fn sleeper(folder: &Path) -> super::super::acp_session::SpawnedAcp {
    let mut command = tokio::process::Command::new("sleep");
    command.arg("30");
    super::super::acp_session::spawn_piped_acp(&mut command, "sleep", folder).expect("a child")
}

fn warm_acp(folder: &Path, session: &str) -> Warm<WarmAcp> {
    Warm {
        item: WarmAcp {
            spawned: sleeper(folder),
            session_id: session.into(),
            effort: None,
            known: super::super::acp_session::AcpSessionState::default(),
        },
        token: None,
        cleanup: Vec::new(),
    }
}

#[tokio::test]
async fn an_acp_session_parked_after_a_clean_turn_is_handed_to_the_next_run() {
    let dir = tempfile::tempdir().unwrap();
    let session = format!("warm-acp-{}", uuid::Uuid::new_v4().simple());
    let engine = format!("warm-engine-{}", uuid::Uuid::new_v4().simple());
    let mut req = SendRequest::for_test(dir.path(), "hi");
    req.session_id = Some(session.clone());
    let token = format!("warm-acp-token-{}", uuid::Uuid::new_v4().simple());
    req.mcp_servers =
        Some(json!({ "misty": { "headers": { "Authorization": format!("Bearer {token}") } } }));

    let (first, _, _) = super::super::fake_acp::core(&engine, "warm-acp-run-1");
    park_acp(&first, &req, Some(9), true, warm_acp(dir.path(), &session));
    assert!(
        take_acp(&first, &req, None).is_none(),
        "no fingerprint, no warm session"
    );

    let (second, registry, _) = super::super::fake_acp::core(&engine, "warm-acp-run-2");
    assert!(registry.get("warm-acp-run-2").unwrap().stdin.is_none());
    let mut taken = take_acp(&second, &req, Some(9)).expect("the parked session");
    assert!(taken.item.alive());
    assert!(registry.get("warm-acp-run-2").unwrap().stdin.is_some());
    assert_eq!(taken.token.as_deref(), Some(token.as_str()));
    assert_eq!(
        super::super::mcp::run_of(&token).as_deref(),
        Some("warm-acp-run-2")
    );
    assert!(take_acp(&second, &req, Some(9)).is_none(), "taken once");
    taken.item.spawned.child.start_kill().unwrap();
    taken.item.spawned.child.wait().await.unwrap();
    assert!(!taken.item.alive());
    park_acp(&second, &req, Some(9), true, taken);
    assert!(
        take_acp(&second, &req, Some(9)).is_none(),
        "a dead child is never parked"
    );
    assert_eq!(super::super::mcp::run_of(&token), None);
}

#[tokio::test]
async fn an_acp_session_after_an_unclean_turn_or_a_dead_child_is_retired() {
    let dir = tempfile::tempdir().unwrap();
    let staged = dir.path().join("staged.png");
    std::fs::write(&staged, b"x").unwrap();
    let session = format!("warm-acp-{}", uuid::Uuid::new_v4().simple());
    let engine = format!("warm-engine-{}", uuid::Uuid::new_v4().simple());
    let mut req = SendRequest::for_test(dir.path(), "hi");
    req.session_id = Some(session.clone());
    let (core, _, _) = super::super::fake_acp::core(&engine, "warm-acp-run-3");

    let mut held = warm_acp(dir.path(), &session);
    held.cleanup = vec![staged.clone()];
    park_acp(&core, &req, Some(3), false, held);
    for _ in 0..100 {
        if !staged.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!staged.exists(), "retiring removes its staged files");
    assert!(take_acp(&core, &req, Some(3)).is_none());

    park_acp(&core, &req, Some(4), true, warm_acp(dir.path(), &session));
    retire_in(dir.path());
    assert!(
        take_acp(&core, &req, Some(4)).is_none(),
        "its folder was retired"
    );

    park_acp(&core, &req, Some(5), true, warm_acp(dir.path(), &session));
    let key = key(&engine, &session);
    let mut parked = ACP.take(&key, 5).unwrap();
    parked.item.spawned.child.start_kill().unwrap();
    parked.item.spawned.child.wait().await.unwrap();
    ACP.park(key, dir.path().to_path_buf(), 5, parked);
    assert!(
        take_acp(&core, &req, Some(5)).is_none(),
        "a child that died while parked is not handed on"
    );
}
