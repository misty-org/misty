use super::*;
use crate::support::TestHome;
use crate::usage_stats::types::QueryRequest;
use crate::usage_stats::{
    background_idle, last_scan_times, prices, query, rescan, sources, ProgressReporter,
    BACKGROUND_IDLE_STOP_MS,
};

fn whole(day: &str) -> QueryRequest {
    QueryRequest {
        from: day.into(),
        to: day.into(),
        bucket: None,
        tz_offset_minutes: 0,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rescan_reads_both_engines_logs_and_the_query_sums_them() {
    let home = Scratch::new("flow-home");
    let _env = TestHome::set(&home.0);
    write_lines(
        &home.path(".claude/projects/-work-alpha/session.jsonl"),
        &[
            claude_line(
                "msg_1",
                "req_1",
                "2026-10-26T08:00:00Z",
                "claude-opus-4-5",
                [10, 100, 5, 2],
            ),
            claude_line(
                "msg_1",
                "req_1",
                "2026-10-26T08:00:00Z",
                "claude-opus-4-5",
                [10, 100, 5, 2],
            ),
            claude_line(
                "msg_2",
                "req_2",
                "2026-10-26T09:00:00Z",
                "claude-opus-4-5",
                [20, 200, 0, 0],
            ),
        ],
    );
    write_lines(
        &home.path(".codex/sessions/2026/10/27/rollout-2026-10-27-abc.jsonl"),
        &[
            codex_meta("thread-1", "/work/codex", None),
            codex_turn("gpt-5.2-codex"),
            codex_tc("2026-10-27T10:00:02.000Z", [50, 10, 30, 5], [50, 10, 30, 5]),
        ],
    );
    std::fs::write(home.path(".codex/sessions/notes.jsonl"), "ignored\n").unwrap();

    let listed = sources().await.unwrap();
    let claude = listed.iter().find(|s| s.engine == "claude").unwrap();
    assert_eq!(claude.status, "ok");
    assert_eq!(claude.files, 1);
    assert!(claude.last_scan_at.is_none());
    let codex = listed.iter().find(|s| s.engine == "codex").unwrap();
    assert_eq!(codex.files, 1);

    let summary = rescan().await.unwrap();
    assert_eq!(summary.files_scanned, 2);
    assert_eq!(summary.events_added, 3);

    let day = query(whole("2026-10-26")).await.unwrap();
    let scanned_at = day.scanned_at.unwrap();
    assert!((scanned_at - summary.scanned_at).abs() < 5_000);
    let row = &day.rows[0];
    assert_eq!(
        (
            row.engine.as_str(),
            row.model.as_str(),
            row.requests,
            row.output
        ),
        ("claude", "claude-opus-4-5", 2, 300)
    );
    assert_eq!(row.input, 30);

    let next = query(whole("2026-10-27")).await.unwrap();
    assert_eq!(next.rows.len(), 1);
    assert_eq!(next.rows[0].engine, "codex");
    assert_eq!(next.rows[0].output, 30);
    assert_eq!(next.rows[0].input, 40);
    assert_eq!(next.rows[0].cache_read, 10);

    let after = sources().await.unwrap();
    assert!(after.iter().all(|s| s.last_scan_at.is_some()));
    let times = last_scan_times(&crate::usage_stats::db_path());
    assert_eq!(times.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_query_is_refused_before_reading_anything() {
    let home = Scratch::new("flow-refused");
    let _env = TestHome::set(&home.0);
    let mut backwards = whole("2026-10-27");
    backwards.to = "2026-10-01".into();
    assert!(query(backwards).await.unwrap_err().contains("is after"));
    let mut bucket = whole("2026-10-27");
    bucket.bucket = Some("week".into());
    assert!(query(bucket).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn engines_with_no_logs_read_as_missing() {
    let home = Scratch::new("flow-missing");
    let _env = TestHome::set(&home.0);
    let listed = sources().await.unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|s| s.status == "missing" && s.files == 0));
    assert!(last_scan_times(&home.path("nowhere/usage.db")).is_empty());
}

#[tokio::test]
async fn the_price_table_says_where_it_came_from() {
    let info = prices().await.unwrap();
    assert!(!info.source.is_empty());
    assert!(info.models > 0);
}

#[test]
fn the_background_scan_stops_after_ten_quiet_minutes() {
    assert!(!background_idle(BACKGROUND_IDLE_STOP_MS, 0));
    assert!(background_idle(BACKGROUND_IDLE_STOP_MS + 1, 0));
    let mut reporter = ProgressReporter::new();
    assert!(reporter.last.is_none());
    reporter.report(&crate::usage_stats::scan::ScanProgress {
        done: 0,
        total: 1,
        engine: "claude".into(),
        finished: false,
    });
    assert!(reporter.last.is_some());
}
