use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::server_api::fake_server::{self, Fake, Reply};

fn hosts(fake: &Fake) -> Hosts {
    Hosts {
        dropbox_api: fake.origin.clone(),
        dropbox_notify: fake.origin.clone(),
        google: fake.origin.clone(),
        graph: fake.origin.clone(),
    }
}

fn http() -> reqwest::Client {
    reqwest::Client::new()
}

struct Watch {
    rounds: AtomicUsize,
    live_for: usize,
    changes: AtomicUsize,
}

impl Watch {
    fn new(live_for: usize) -> Self {
        Self {
            rounds: AtomicUsize::new(0),
            live_for,
            changes: AtomicUsize::new(0),
        }
    }

    fn present(&self) -> bool {
        self.rounds.fetch_add(1, Ordering::SeqCst) < self.live_for
    }

    fn changed(&self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
    }

    fn changes(&self) -> usize {
        self.changes.load(Ordering::SeqCst)
    }
}

fn feed<'a>(
    http: &'a reqwest::Client,
    hosts: &'a Hosts,
    token: &'a (dyn Fn() -> Result<String, String> + Sync),
    present: &'a (dyn Fn() -> bool + Sync),
    changed: &'a (dyn Fn() + Sync),
) -> Feed<'a> {
    Feed {
        http,
        hosts,
        every: Duration::from_millis(1),
        token,
        present,
        changed,
    }
}

fn signed() -> Result<String, String> {
    Ok("tok".into())
}

#[test]
fn only_drives_with_a_change_feed_are_followed() {
    for service in ["gdrive", "onedrive", "dropbox"] {
        assert!(has_feed(service), "{service}");
    }
    for service in ["s3", "webdav", "sftp", ""] {
        assert!(!has_feed(service), "{service}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn dropbox_waits_on_its_cursor_and_starts_over_after_a_change() {
    let polls = Arc::new(AtomicUsize::new(0));
    let cursors = Arc::new(AtomicUsize::new(0));
    let fake = {
        let (polls, cursors) = (polls.clone(), cursors.clone());
        fake_server::start(move |seen, _| match seen.path.as_str() {
            "/2/files/list_folder/get_latest_cursor" => {
                let n = cursors.fetch_add(1, Ordering::SeqCst) + 1;
                Reply::json(200, json!({ "cursor": format!("c{n}") }))
            }
            "/2/files/list_folder/longpoll" => {
                let changed = polls.fetch_add(1, Ordering::SeqCst) > 0;
                Reply::json(200, json!({ "changes": changed, "backoff": 0 }))
            }
            _ => Reply::json(404, json!({})),
        })
        .await
    };
    let (http, hosts, watch) = (http(), hosts(&fake), Watch::new(2));
    let (present, changed) = (|| watch.present(), || watch.changed());
    let following = feed(&http, &hosts, &signed, &present, &changed);

    dropbox(&following, "/Photos/", &mut Mark::default())
        .await
        .unwrap();
    assert_eq!(watch.changes(), 1);
    let seen = fake.seen();
    let asked: Vec<_> = seen.iter().map(|one| one.path.as_str()).collect();
    assert_eq!(
        asked,
        [
            "/2/files/list_folder/get_latest_cursor",
            "/2/files/list_folder/longpoll",
            "/2/files/list_folder/longpoll",
            "/2/files/list_folder/get_latest_cursor",
        ]
    );
    assert_eq!(
        seen[0].json(),
        json!({ "path": "/Photos", "recursive": true })
    );
    assert_eq!(seen[0].header("authorization"), Some("Bearer tok"));
    assert_eq!(seen[1].json(), json!({ "cursor": "c1", "timeout": 480 }));
    assert_eq!(seen[1].header("authorization"), None);
    assert_eq!(seen[2].json()["cursor"], "c1");
}

#[tokio::test(flavor = "multi_thread")]
async fn dropbox_follows_the_whole_drive_when_its_root_is_the_top() {
    let fake = fake_server::start(|_, _| Reply::json(200, json!({ "cursor": "c" }))).await;
    let (http, hosts) = (http(), hosts(&fake));
    let following = feed(&http, &hosts, &signed, &|| false, &|| {});
    dropbox(&following, "/", &mut Mark::default())
        .await
        .unwrap();
    assert_eq!(fake.seen()[0].json()["path"], "");
}

#[tokio::test(flavor = "multi_thread")]
async fn google_drive_reads_every_page_and_reports_a_round_with_changes_once() {
    let fake = fake_server::start(|seen, _| {
        let path = seen.decoded_path();
        if path == "/drive/v3/changes/startPageToken" {
            return Reply::json(200, json!({ "startPageToken": "p1" }));
        }
        let page = path
            .split("pageToken=")
            .nth(1)
            .and_then(|rest| rest.split('&').next())
            .unwrap_or("");
        match page {
            "p1" => Reply::json(
                200,
                json!({ "changes": [{ "fileId": "f" }], "nextPageToken": "p2" }),
            ),
            "p2" => Reply::json(200, json!({ "changes": [], "newStartPageToken": "p3" })),
            "p3" => Reply::json(200, json!({ "changes": [], "newStartPageToken": "p4" })),
            _ => Reply::json(400, json!({})),
        }
    })
    .await;
    let (http, hosts, watch) = (http(), hosts(&fake), Watch::new(2));
    let (present, changed) = (|| watch.present(), || watch.changed());
    let following = feed(&http, &hosts, &signed, &present, &changed);

    gdrive(&following, &mut Mark::default()).await.unwrap();
    assert_eq!(watch.changes(), 1);
    let seen = fake.seen();
    let pages: Vec<_> = seen[1..].iter().map(|one| one.decoded_path()).collect();
    assert_eq!(pages.len(), 3);
    for (asked, page) in pages.iter().zip(["p1", "p2", "p3"]) {
        assert!(asked.contains(&format!("pageToken={page}&")), "{asked}");
        assert!(asked.contains("pageSize=100"));
    }
    assert!(seen
        .iter()
        .all(|one| one.header("authorization") == Some("Bearer tok")));
}

#[tokio::test(flavor = "multi_thread")]
async fn onedrive_follows_its_links_and_keeps_the_newest_delta() {
    let fake = fake_server::start(|seen, origin| {
        let link = |token: &str| format!("{origin}/delta?token={token}");
        match seen.path.as_str() {
            "/v1.0/me/drive/root/delta?token=latest" => {
                Reply::json(200, json!({ "@odata.deltaLink": link("d1") }))
            }
            "/delta?token=d1" => Reply::json(
                200,
                json!({ "value": [{ "id": "x" }], "@odata.nextLink": link("d2") }),
            ),
            "/delta?token=d2" => {
                Reply::json(200, json!({ "value": [], "@odata.deltaLink": link("d3") }))
            }
            "/delta?token=d3" => {
                Reply::json(200, json!({ "value": [], "@odata.deltaLink": link("d4") }))
            }
            _ => Reply::json(404, json!({})),
        }
    })
    .await;
    let (http, hosts, watch) = (http(), hosts(&fake), Watch::new(2));
    let (present, changed) = (|| watch.present(), || watch.changed());
    let following = feed(&http, &hosts, &signed, &present, &changed);

    onedrive(&following, &mut Mark::default()).await.unwrap();
    assert_eq!(watch.changes(), 1);
    let asked: Vec<_> = fake.seen().iter().map(|one| one.path.clone()).collect();
    assert_eq!(
        asked,
        [
            "/v1.0/me/drive/root/delta?token=latest",
            "/delta?token=d1",
            "/delta?token=d2",
            "/delta?token=d3",
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_feed_that_cannot_start_says_why() {
    let fake = fake_server::start(|seen, _| match seen.path.as_str() {
        "/drive/v3/changes/startPageToken" => Reply::json(401, json!({})),
        "/v1.0/me/drive/root/delta?token=latest" => Reply::json(200, json!({})),
        _ => Reply::bytes(200, b"not json"),
    })
    .await;
    let (http, hosts) = (http(), hosts(&fake));
    let following = feed(&http, &hosts, &signed, &|| true, &|| {});
    assert_eq!(
        gdrive(&following, &mut Mark::default()).await.unwrap_err(),
        "The storage answered 401 Unauthorized."
    );
    assert_eq!(
        onedrive(&following, &mut Mark::default())
            .await
            .unwrap_err(),
        "OneDrive sent no delta link."
    );
    assert_eq!(
        dropbox(&following, "", &mut Mark::default())
            .await
            .unwrap_err(),
        "Dropbox sent no cursor."
    );

    let signed_out = || Err::<String, String>("Sign in to that storage again.".into());
    let asking = feed(&http, &hosts, &signed_out, &|| true, &|| {});
    let before = fake.seen().len();
    assert_eq!(
        gdrive(&asking, &mut Mark::default()).await.unwrap_err(),
        "Sign in to that storage again."
    );
    assert_eq!(fake.seen().len(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn onedrive_s_sign_in_goes_to_no_other_address() {
    let fake = fake_server::start(|_, _| {
        Reply::json(
            200,
            json!({ "@odata.deltaLink": "https://elsewhere.example/delta?token=d1" }),
        )
    })
    .await;
    let (http, hosts) = (http(), hosts(&fake));
    let following = feed(&http, &hosts, &signed, &|| true, &|| {});
    assert_eq!(
        onedrive(&following, &mut Mark::default())
            .await
            .unwrap_err(),
        "OneDrive named an address that isn't its own."
    );
    assert_eq!(fake.seen().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_feed_goes_on_from_where_it_was_after_a_failure() {
    let down = Arc::new(AtomicUsize::new(0));
    let fake = {
        let down = down.clone();
        fake_server::start(move |seen, origin| {
            let path = seen.decoded_path();
            let link = |token: &str| format!("{origin}/delta?token={token}");
            match path.as_str() {
                "/2/files/list_folder/get_latest_cursor" => {
                    Reply::json(200, json!({ "cursor": "new" }))
                }
                "/drive/v3/changes/startPageToken" => {
                    Reply::json(200, json!({ "startPageToken": "new" }))
                }
                _ if path.contains("pageToken=p1&") => Reply::json(
                    200,
                    json!({ "changes": [{ "fileId": "f" }], "nextPageToken": "p2" }),
                ),
                "/delta?token=d1" => Reply::json(
                    200,
                    json!({ "value": [{ "id": "x" }], "@odata.nextLink": link("d2") }),
                ),
                _ if down.fetch_add(1, Ordering::SeqCst) == 0 => Reply::json(502, json!({})),
                "/2/files/list_folder/longpoll" => Reply::json(200, json!({ "changes": false })),
                "/delta?token=d2" => {
                    Reply::json(200, json!({ "value": [], "@odata.deltaLink": link("d3") }))
                }
                _ => Reply::json(200, json!({ "changes": [], "newStartPageToken": "p3" })),
            }
        })
        .await
    };
    let (http, hosts) = (http(), hosts(&fake));

    let watch = Watch::new(2);
    let (present, changed) = (|| watch.present(), || watch.changed());
    let following = feed(&http, &hosts, &signed, &present, &changed);
    let mut mark = Mark {
        at: Some("c1".into()),
        missed: false,
    };
    assert!(dropbox(&following, "", &mut mark).await.is_err());
    dropbox(&following, "", &mut mark).await.unwrap();
    let seen = fake.seen();
    assert_eq!(seen.len(), 2, "it never asked for a new cursor");
    assert!(seen.iter().all(|one| one.json()["cursor"] == "c1"));

    // The page before the failure had a change, which isn't forgotten.
    down.store(0, Ordering::SeqCst);
    let watch = Watch::new(2);
    let (present, changed) = (|| watch.present(), || watch.changed());
    let following = feed(&http, &hosts, &signed, &present, &changed);
    mark.at = Some("p1".into());
    assert!(gdrive(&following, &mut mark).await.is_err());
    assert_eq!((watch.changes(), mark.at.as_deref()), (0, Some("p2")));
    gdrive(&following, &mut mark).await.unwrap();
    assert_eq!((watch.changes(), mark.at.as_deref()), (1, Some("p3")));

    down.store(0, Ordering::SeqCst);
    let watch = Watch::new(2);
    let (present, changed) = (|| watch.present(), || watch.changed());
    let following = feed(&http, &hosts, &signed, &present, &changed);
    mark.at = Some(format!("{}/delta?token=d1", fake.origin));
    assert!(onedrive(&following, &mut mark).await.is_err());
    onedrive(&following, &mut mark).await.unwrap();
    assert_eq!(watch.changes(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_is_listed_again_when_the_service_forgot_where_its_feed_was() {
    let fake = fake_server::start(|seen, _| {
        let path = seen.decoded_path();
        if path.ends_with("startPageToken") {
            Reply::json(200, json!({ "startPageToken": "new" }))
        } else if path.contains("pageToken=old&") {
            Reply::json(410, json!({}))
        } else {
            Reply::json(200, json!({ "changes": [], "newStartPageToken": "new" }))
        }
    })
    .await;
    let (http, hosts, watch) = (http(), hosts(&fake), Watch::new(1));
    let (present, changed) = (|| watch.present(), || watch.changed());
    let following = feed(&http, &hosts, &signed, &present, &changed);
    let mut mark = Mark {
        at: Some("old".into()),
        missed: false,
    };
    assert!(gdrive(&following, &mut mark).await.is_err());
    assert_eq!(watch.changes(), 0);
    gdrive(&following, &mut mark).await.unwrap();
    assert_eq!(watch.changes(), 1);
}
