use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;
use serde_json::json;

fn begin(db: &Connection, run: &str, account: &str, profile: &str, space: &str, at: i64) {
    record_start(db,run,&json!({"account":account,"profile":profile,"space_id":space,"conversation_id":"private-chat","engine":{"id":"codex","model":"initial"}}),at).unwrap();
}

#[test]
fn counts_calls_once_and_excludes_compaction_and_context_sizes() {
    let mut db = Connection::open_in_memory().unwrap();
    storage::store::migrate(&mut db).unwrap();
    begin(&db, "run", "me", "p", "a", 1);
    for event in [
        json!({"type":"usage.updated","window":1000,"used":800}),
        json!({"type":"usage.updated","input":3,"output":5,"reasoning":2,"cacheRead":2,"threadTotal":9010}),
        json!({"type":"usage.updated","input":3,"output":5,"reasoning":2,"cacheRead":2,"threadTotal":9010}),
        json!({"type":"usage.updated","input":2,"output":3,"cacheWrite":1,"threadTotal":9016}),
        json!({"type":"usage.updated","input":540,"contextOnly":true}),
        json!({"type":"engine.model","model":"served"}),
    ] {
        assert!(matters(event["type"].as_str().unwrap()));
        record_event(&db, "run", &event, 2).unwrap();
    }
    let report = history(&db, "me", "p", "a", 3).unwrap();
    let item = &report.samples[0];
    assert_eq!(
        (
            item.input,
            item.output,
            item.reasoning,
            item.cache_read,
            item.cache_write
        ),
        (5, 8, 2, 2, 1)
    );
    assert_eq!(item.model, "served");
    assert_eq!(item.cost_usd, None);
    let serialized = serde_json::to_string(&report).unwrap();
    assert!(!serialized.contains("private-chat") && !serialized.contains("threadTotal"));
}

#[tokio::test]
async fn usage_is_scoped_to_the_registered_window_and_local_ledger() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    let fixture = Fixture::new();
    let db = fixture.store().connect().unwrap();
    let now = now_ms();
    for (run, account, profile, space) in [
        ("one", "me", "p", "a"),
        ("two", "me", "p", "b"),
        ("three", "you", "p", "a"),
        ("four", "me", "q", "a"),
        ("five", "me", "p", ""),
    ] {
        begin(&db, run, account, profile, space, now);
        for input in [3, 6] {
            record_event(
                &db,
                run,
                &json!({"type":"usage.updated","model":run,"input":input,"costUsd":0.0}),
                now,
            )
            .unwrap();
        }
    }
    let label = "window-7358";
    let webview = fixture.window(label, "me");
    app_windows::set_current(
        label,
        app_windows::WindowState {
            profile: "p".into(),
            window_id: "test".into(),
            space: Some("a".into()),
        },
    );
    let read = |account: &str, profile: &str, space: &str| {
        agent_run_usage(
            fixture.handle(),
            webview.clone(),
            account.into(),
            profile.into(),
            Some(space.into()),
        )
    };
    let report = read("me", "p", "a").await.unwrap();
    assert_eq!(report.samples.len(), 1);
    let sample = &report.samples[0];
    assert_eq!(sample.model, "one");
    assert_eq!(sample.input, 6);
    assert_eq!(sample.cost_usd, Some(0.0));
    assert!(read("you", "p", "a").await.is_err());
    assert!(read("me", "q", "a").await.is_err());
    assert!(read("me", "p", "b").await.is_err());
    assert!(read("me", "p", "").await.is_err());
    app_windows::forget_current(label);
    assert!(read("me", "p", "a").await.is_err());
    assert!(history(&db, "me", "p", "a", now + 91 * 86_400_000)
        .unwrap()
        .samples
        .is_empty());
}
