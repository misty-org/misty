use super::*;

use serde_json::json;

fn begin(db: &Connection, run: &str, account: &str, profile: &str, space: &str, at: i64) {
    record_start(db,run,&json!({"account":account,"profile":profile,"space_id":space,"conversation_id":"private-chat","engine":{"id":"codex","model":"initial"}}),at).unwrap();
}

#[test]
fn counts_calls_once_and_excludes_compaction_and_context_sizes() {
    let mut db = Connection::open_in_memory().unwrap();
    misty_core::storage::store::migrate(&mut db).unwrap();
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
    let report = history(&db, "me", "p", Some("a"), 3).unwrap();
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
