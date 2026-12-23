use super::*;

use serde_json::json;
use std::cell::RefCell;
use tauri::Manager;

pub(super) fn single_request(args: &[&str]) -> Result<String, String> {
    assert_eq!(
        args,
        [
            "pr",
            "merge",
            "10",
            "--merge",
            "--match-head-commit",
            &target().head_sha,
            "--repo",
            "github.com/org/repo"
        ]
    );
    Ok("ok".into())
}

pub(super) fn response() -> Value {
    json!([{"number":11,"base":{"ref":"trunk"},"pull_requests":[
        {"number":7,"title":"start","draft":false,"head":{"ref":"a","sha":"a".repeat(40)},"state":"open","merged_at":null},
        {"number":8,"title":"middle","draft":false,"head":{"ref":"b","sha":"b".repeat(40)},"state":"open","merged_at":null},
        {"number":9,"title":"end","draft":true,"head":{"ref":"c","sha":"c".repeat(40)},"state":"open","merged_at":null}
    ]}])
}

pub(super) fn target() -> Target {
    Target {
        account: "person".into(),
        folder: "/unused".into(),
        remote: "https://github.com/org/repo".into(),
        number: 8,
        url: "https://github.com/org/repo/pull/8".into(),
        head_sha: "b".repeat(40),
    }
}
pub(super) fn decode(rows: &Value) -> Result<Stack, &'static str> {
    wire::decode(rows, 8, &target().head_sha, &json!({"login":"sam"}))?.ok_or(CHANGED)
}
#[test]
fn only_exact_unsupported_or_empty_results_allow_an_ordinary_review() {
    assert_eq!(
        wire::response(
            false,
            b"HTTP/2.0 404 Not Found\r\nContent-Type: application/json\r\n\r\n{}"
        )
        .unwrap(),
        json!([])
    );
    assert_eq!(
        wire::response(true, b"HTTP/2.0 200 OK\n\n[]").unwrap(),
        json!([])
    );
    for response in [
        "HTTP/2.0 403 Forbidden\n\n404",
        "HTTP/2.0 500 Error\n\n[]",
        "404",
        "invalid",
    ] {
        assert!(wire::response(false, response.as_bytes()).is_err());
    }
    assert!(wire::decode(&json!([]), 8, "", &json!(null))
        .unwrap()
        .is_none());
    assert!(decode(&json!([response()[0], response()[0]])).is_err());
    for (key, v) in [
        ("state", json!("unknown")),
        ("number", json!(7)),
        ("head", json!({"ref":"a","sha":"0".repeat(40)})),
    ] {
        let mut raw = response();
        raw[0]["pull_requests"][1][key] = v;
        assert!(decode(&raw).is_err());
    }
}

#[test]
fn pins_the_whole_ordered_review_but_merges_only_through_selected_layer() {
    let mut stack = decode(&response()).unwrap();
    let snapshot = |s: &Stack| Snapshot {
        head: target().head_sha,
        stack: Some(s.clone()),
        node: Some("pr".into()),
        armed: Some(false),
    };
    let approved = |s: &Stack, e: &Stack| merge::approved(&snapshot(s), &target(), e, "squash");
    let body = approved(&stack, &stack).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"sha":target().head_sha,"merge_action":"default","merge_method":"squash"})
    );
    for change in 0..4 {
        let mut other = stack.clone();
        match change {
            0 => other.viewer = "else".into(),
            1 => other.layers.reverse(),
            2 => other.layers[0].head_sha = "f".repeat(40),
            _ => other.number = 16,
        }
        assert!(approved(&other, &stack).is_err())
    }
    stack.layers[0].is_draft = true;
    assert!(approved(&stack, &stack).is_err());
    stack.layers[0].state = "closed".into();
    assert!(approved(&stack, &stack).is_err());
    stack.layers[0].state = "merged".into();
    assert!(approved(&stack, &stack).is_ok());
    assert!(merge::approved(&snapshot(&stack), &target(), &stack, "--admin").is_err())
}

#[test]
fn queues_and_malformed_receipts_cannot_claim_a_merge() {
    assert_eq!(
        merge::outcome(&json!({"status":"enqueued","details":{}})),
        Ok("pending")
    );
    assert_eq!(
        merge::outcome(&json!({"status":"merged","details":{}})),
        Ok("merged")
    );
    assert!(merge::outcome(&json!({"status":"merged"})).is_err());
    for uuid in ["a/b", "../../else", "", "?user"] {
        assert!(merge::poll(&json!({"status":"pending","details":{"uuid":uuid}})).is_err());
    }
}

pub(super) fn automatic(query: &str, vars: Value) -> Result<Value, &'static str> {
    assert!(query.starts_with("mutation EnablePullRequestAutoMerge"));
    assert_eq!(
        vars,
        json!({"input":{"pullRequestId":"pr","mergeMethod":"SQUASH","includeStack":true,"expectedHeadOid":target().head_sha}})
    );
    WRITES.with(|w| w.borrow_mut().push(vars));
    Ok(
        json!({"enablePullRequestAutoMerge":{"pullRequest":{"id":"pr","number":8,"headRefOid":target().head_sha,"merged":false,"autoMergeRequest":{"enabledAt":"time"}}}}),
    )
}

tokio::task_local! {static WRITES:RefCell<Vec<Value>>;}
pub(super) async fn request(path: &str, body: Option<Vec<u8>>) -> Result<Value, &'static str> {
    match path {
        "user" => Ok(json!({"login":"sam"})),
        "repos/org/repo/pulls/7" | "repos/org/repo/pulls/9" => {
            assert!(body.is_none());
            Ok(super::hydrate::sample(if path.ends_with('7') {
                7
            } else {
                9
            }))
        }
        "repos/org/repo/pulls/10" => Ok(
            json!({"number":10,"html_url":"https://github.com/org/repo/pull/10","head":{"sha":target().head_sha}}),
        ),
        "repos/org/repo/pulls/8" => Ok(
            json!({"number":8,"auto_merge":null,"node_id":"pr","html_url":target().url,"title":"middle","state":"open","draft":false,"merged_at":null,"head":{"ref":"b","sha":target().head_sha}}),
        ),
        "repos/org/repo/pulls/8/merge-async" => {
            WRITES.with(|w| {
                w.borrow_mut()
                    .push(serde_json::from_slice(&body.unwrap()).unwrap())
            });
            Err("lost receipt")
        }
        _ => panic!("unexpected route {path}"),
    }
}
pub(super) async fn listing(path: &str) -> Result<Value, &'static str> {
    if path == "repos/org/repo/stacks?pull_request=10" {
        return Ok(json!([]));
    }
    assert_eq!(path, "repos/org/repo/stacks?pull_request=8");
    Ok(response())
}

#[tokio::test]
async fn ordinary_merge_cannot_bypass_stack_guard_and_lost_receipt_never_replays() {
    use crate::agents::run_control::windows::note_window;
    use crate::app::runtime::MistyRuntime;
    let dir = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(
        dir.path().to_path_buf(),
    )));
    let label = "window-59512";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = || app.get_webview(label).unwrap();
    let mut t = target();
    let root = dir.path().join("checkout");
    let repo = git2::Repository::init(&root).unwrap();
    repo.remote("origin", &t.remote).unwrap();
    t.folder = root.canonicalize().unwrap().to_string_lossy().into_owned();
    let db = app.state::<MistyRuntime>().environment.store();
    crate::engines::store::add_project(&db, &t.account, &t.folder).unwrap();
    note_window(label, &t.account);
    WRITES
        .scope(Default::default(), async {
            let expected = repo_pr_stack_read(view(), t.clone())
                .await
                .unwrap()
                .unwrap();
            for auto in [false, true] {
                assert_eq!(
                    single(
                        &view(),
                        None,
                        &t.folder,
                        t.number,
                        SingleAction::Merge { auto, method: None },
                        None
                    )
                    .await
                    .unwrap_err(),
                    STACK_ONLY
                );
                assert_eq!(
                    single(
                        &view(),
                        Some(t.clone()),
                        &t.folder,
                        t.number,
                        SingleAction::Merge {
                            auto,
                            method: Some("merge")
                        },
                        Some(&t.head_sha)
                    )
                    .await
                    .unwrap_err(),
                    STACK_ONLY
                );
            }
            assert_eq!(
                single(
                    &view(),
                    None,
                    &t.folder,
                    10,
                    SingleAction::Merge {
                        auto: false,
                        method: Some("merge")
                    },
                    Some(&t.head_sha)
                )
                .await
                .unwrap()
                .as_deref(),
                Some("ok")
            );
            let mut changed = expected.clone();
            changed.layers[0].head_sha = "d".repeat(40);
            assert_eq!(
                single(
                    &view(),
                    None,
                    &t.folder,
                    t.number,
                    SingleAction::DisableAuto,
                    None
                )
                .await
                .unwrap_err(),
                STACK_ONLY
            );
            assert_eq!(
                repo_pr_stack_auto(
                    view(),
                    t.clone(),
                    changed.clone(),
                    Some("squash".into()),
                    true
                )
                .await
                .unwrap_err(),
                CHANGED
            );
            assert_eq!(
                repo_pr_stack_auto(view(), t.clone(), expected.clone(), None, false)
                    .await
                    .unwrap_err(),
                CHANGED
            );
            assert_eq!(
                repo_pr_stack_auto(
                    view(),
                    t.clone(),
                    expected.clone(),
                    Some("squash".into()),
                    true
                )
                .await
                .unwrap(),
                "enabled"
            );
            assert_eq!(
                repo_pr_stack_merge(view(), t.clone(), changed, "merge".into())
                    .await
                    .unwrap_err(),
                CHANGED
            );
            assert_eq!(
                repo_pr_stack_merge(view(), t.clone(), expected.clone(), "squash".into())
                    .await
                    .unwrap_err(),
                UNCONFIRMED
            );
            repo.remote_set_url("origin", "https://github.com/org/moved")
                .unwrap();
            assert!(repo_pr_stack_merge(view(), t, expected, "rebase".into())
                .await
                .is_err());
            WRITES.with(|w| assert_eq!(w.borrow().len(), 2));
        })
        .await;
}
