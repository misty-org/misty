use super::*;

fn record(url: &str, title: &str, typed: bool) {
    browser_history_record(BrowserHistoryRecordRequest {
        url: url.to_owned(),
        title: title.to_owned(),
        typed,
    })
    .unwrap();
}

fn suggest(query: &str, limit: Option<u32>) -> Vec<BrowserHistoryEntry> {
    browser_history_suggest(BrowserHistorySuggestRequest {
        query: query.to_owned(),
        limit,
    })
    .unwrap()
}

fn list(query: &str, before: Option<i64>, limit: Option<u32>) -> Vec<BrowserHistoryEntry> {
    browser_history_list(BrowserHistoryListRequest {
        query: query.to_owned(),
        before,
        limit,
    })
    .unwrap()
}

fn urls(entries: &[BrowserHistoryEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.url.as_str()).collect()
}

fn download(id: &str) -> Option<BrowserDownloadEntry> {
    browser_downloads_list()
        .unwrap()
        .into_iter()
        .find(|entry| entry.id == id)
}

#[test]
fn only_web_addresses_of_a_sane_length_are_kept() {
    assert!(web_address("https://a.example"));
    assert!(web_address("http://a.example"));
    assert!(!web_address("file:///etc/hosts"));
    assert!(!web_address("misty://settings"));
    assert!(!web_address(&format!("https://{}", "a".repeat(MAX_TEXT))));
}

#[test]
fn titles_are_trimmed_and_cut() {
    assert_eq!(clipped("  Inbox  "), "Inbox");
    assert_eq!(clipped(&"é".repeat(400)).chars().count(), 300);
}

#[test]
fn history_and_downloads_are_kept_on_this_computer() {
    record("file:///libtest/secret", "Secret", true);
    assert!(suggest("libtest/secret", None).is_empty());

    record("https://libtest.example/a", "Alpha page", false);
    std::thread::sleep(std::time::Duration::from_millis(3));
    record("https://libtest.example/b", "Beta page", true);
    std::thread::sleep(std::time::Duration::from_millis(3));
    record("https://libtest.example/c", "", false);
    record("https://libtest.example/c", "", false);
    record("https://libtest.example/c", "Gamma", false);
    record("https://libtest.example/c", "", false);

    let found = suggest("libtest.example", None);
    assert_eq!(
        urls(&found),
        [
            "https://libtest.example/b",
            "https://libtest.example/c",
            "https://libtest.example/a"
        ]
    );
    assert_eq!(found[1].title, "Gamma");
    assert_eq!(suggest("libtest.example", Some(0)).len(), 1);
    assert!(suggest("   ", None).is_empty());
    assert_eq!(urls(&suggest("alpha", None)), ["https://libtest.example/a"]);

    std::thread::sleep(std::time::Duration::from_millis(3));
    record("https://libtest.example/100%_off", "Sale", false);
    assert_eq!(
        urls(&suggest("100%_", None)),
        ["https://libtest.example/100%_off"]
    );
    assert!(suggest("libtest.example/1_0", None).is_empty());

    browser_history_set_title(BrowserHistoryTitleRequest {
        url: "https://libtest.example/a".to_owned(),
        title: "  Renamed  ".to_owned(),
    })
    .unwrap();
    browser_history_set_title(BrowserHistoryTitleRequest {
        url: "https://libtest.example/b".to_owned(),
        title: "   ".to_owned(),
    })
    .unwrap();
    let titled = list("libtest.example", None, None);
    let title_of = |url: &str| {
        titled
            .iter()
            .find(|entry| entry.url == url)
            .map(|entry| entry.title.clone())
            .unwrap()
    };
    assert_eq!(title_of("https://libtest.example/a"), "Renamed");
    assert_eq!(title_of("https://libtest.example/b"), "Beta page");

    let newest_first = list("libtest.example", None, None);
    assert_eq!(newest_first[0].url, "https://libtest.example/100%_off");
    assert!(newest_first
        .windows(2)
        .all(|pair| pair[0].last_visit >= pair[1].last_visit));
    let older = list("libtest.example", Some(newest_first[1].last_visit), None);
    assert!(older
        .iter()
        .all(|entry| entry.last_visit < newest_first[1].last_visit));
    assert_eq!(list("libtest.example", None, Some(2)).len(), 2);

    let recent = browser_history_recent(BrowserHistoryRecentRequest { limit: Some(1) }).unwrap();
    assert_eq!(recent.len(), 1);

    browser_history_forget(BrowserHistoryForgetRequest {
        url: "https://libtest.example/a".to_owned(),
    })
    .unwrap();
    assert!(suggest("Renamed", None).is_empty());

    let folder = tempfile::tempdir().unwrap();
    let kept = folder.path().join("report.pdf");
    std::fs::write(&kept, b"pdf").unwrap();
    download_started(
        "libtest-1",
        "https://libtest.example/report",
        &kept,
        "space-1",
    );
    download_started(
        "libtest-2",
        "https://libtest.example/gone",
        &folder.path().join("gone.zip"),
        "",
    );
    download_started(
        "libtest-3",
        "https://libtest.example/slow",
        &folder.path().join("slow.iso"),
        "",
    );
    let running = download("libtest-1").unwrap();
    assert_eq!(running.state, "in_progress");
    assert_eq!(running.file_name, "report.pdf");
    assert_eq!(running.space_id, "space-1");
    assert!(!running.exists);
    assert!(running.finished_at.is_none());

    download_finished("libtest-1", "", true, None);
    let done = download("libtest-1").unwrap();
    assert_eq!(done.state, "finished");
    assert!(done.exists);
    assert_eq!(done.path, kept.to_string_lossy());
    assert!(done.finished_at.is_some());

    let moved = folder.path().join("renamed.zip");
    download_finished(
        "libtest-2",
        &moved.to_string_lossy(),
        false,
        Some("Network error"),
    );
    let failed = download("libtest-2").unwrap();
    assert_eq!(failed.state, "failed");
    assert_eq!(failed.error.as_deref(), Some("Network error"));
    assert_eq!(failed.file_name, "renamed.zip");
    assert!(!failed.exists);

    download_paused("libtest-3", true);
    assert_eq!(download("libtest-3").unwrap().state, "paused");
    download_stopped("libtest-2");
    assert_eq!(download("libtest-2").unwrap().state, "failed");

    browser_downloads_clear().unwrap();
    assert!(download("libtest-1").is_none());
    assert!(download("libtest-2").is_none());
    assert_eq!(download("libtest-3").unwrap().state, "paused");
    download_paused("libtest-3", false);
    download_stopped("libtest-3");
    assert_eq!(download("libtest-3").unwrap().state, "stopped");
    download_finished("libtest-3", "", false, Some("late"));
    assert_eq!(download("libtest-3").unwrap().state, "stopped");

    browser_history_clear().unwrap();
    assert!(list("", None, None).is_empty());
}
