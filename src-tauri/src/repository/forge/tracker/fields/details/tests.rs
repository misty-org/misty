use super::*;
use serde_json::json;

const REPO: &str = "repos/acme/app";
fn target(pr: bool, n: u64) -> Target {
    let remote = "https://github.com/acme/app";
    let route = if pr { "pull" } else { "issues" };
    Target {
        account: "owner".into(),
        folder: String::new(),
        remote: remote.into(),
        number: n,
        url: format!("{remote}/{route}/{n}"),
        head_sha: pr.then(|| "a".repeat(40)),
    }
}
fn item(pr: bool, n: u64) -> Value {
    let t = target(pr, n);
    json!({"id":n+800,"number":n,"title":"Title","body":null,"head":{"sha":t.head_sha},
        "html_url":t.url,"state":"open","updated_at":"2026-01-01T00:00:00Z"})
}
fn viewer() -> Value {
    json!({"id":4,"login":"tester"})
}
fn snapshot(pr: bool, n: u64) -> Details {
    parse(&target(pr, n), &item(pr, n), &viewer()).unwrap()
}
#[test]
fn title_and_body_are_partial_patches_over_stdin_for_the_correct_item_kind() {
    let text = "@/not-a-file\n--repo other/scope\n{owner}\n  ";
    for pr in [false, true] {
        let old = snapshot(pr, 7);
        let t = target(pr, 7);
        let edit = Operation::Edit {
            title: None,
            body: Some(text.into()),
        };
        let req = edit.request(&t, REPO, &old, None).unwrap();
        let endpoint = if pr {
            "repos/acme/app/pulls/7"
        } else {
            "repos/acme/app/issues/7"
        };
        assert_eq!(
            req.args,
            [
                "api",
                "--hostname",
                "github.com",
                "-X",
                "PATCH",
                endpoint,
                "--input",
                "-"
            ]
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&req.stdin.unwrap()).unwrap(),
            json!({"body":text})
        );
        for title in [
            None,
            Some(String::new()),
            Some("Title".into()),
            Some("oops\ntext".into()),
            Some("x".repeat(257)),
        ] {
            assert!(Operation::Edit { title, body: None }
                .request(&t, REPO, &old, None)
                .is_err());
        }
        let mut changed = item(pr, 7);
        changed["body"] = json!("another person's work");
        assert_ne!(
            old.revision,
            parse(&t, &changed, &viewer()).unwrap().revision
        );
        assert!(parse(&t, &item(!pr, 7), &viewer()).is_err());
        if pr {
            changed["head"]["sha"] = json!("b".repeat(40));
            assert!(parse(&t, &changed, &viewer()).is_err());
        }
    }
}
#[test]
fn issue_only_reasons_preserve_target_and_reject_self_pr_or_stale_duplicates() {
    let old = snapshot(false, 7);
    let t = target(false, 7);
    for (reason, name) in [
        (Reason::Completed, "completed"),
        (Reason::NotPlanned, "not planned"),
    ] {
        let close = Operation::Close { reason };
        let req = close.request(&t, REPO, &old, None).unwrap();
        assert_eq!(
            req.args,
            [
                "issue",
                "close",
                "7",
                "--repo",
                "github.com/acme/app",
                "--reason",
                name
            ]
        );
        assert!(req.stdin.is_none());
        assert!(close
            .request(&target(true, 7), REPO, &snapshot(true, 7), None)
            .is_err());
    }
    let mut closed = item(false, 7);
    closed["state"] = json!("closed");
    let prior = parse(&t, &closed, &viewer()).unwrap();
    assert_eq!(
        Operation::Reopen
            .request(&t, REPO, &prior, None)
            .unwrap()
            .args,
        ["issue", "reopen", "7", "--repo", "github.com/acme/app"]
    );
    assert!(Operation::Reopen.request(&t, REPO, &old, None).is_err());
    for id in [0, 7, 9007199254740992] {
        assert!(duplicate_target(&t, id).is_err())
    }
    assert!(duplicate_target(&target(true, 7), 8).is_err());
    let other = snapshot(false, 8);
    let duplicate = Operation::Duplicate {
        number: 8,
        revision: other.revision.clone(),
    };
    assert_eq!(
        duplicate
            .request(&t, REPO, &old, Some(&other))
            .unwrap()
            .args,
        [
            "issue",
            "close",
            "7",
            "--repo",
            "github.com/acme/app",
            "--duplicate-of",
            "8"
        ]
    );
    assert!(duplicate
        .request(&t, REPO, &old, Some(&snapshot(false, 9)))
        .is_err());
    assert!(duplicate
        .request(&t, REPO, &old, Some(&snapshot(true, 8)))
        .is_err());
    assert!(duplicate.request(&t, REPO, &old, None).is_err());
    assert!(duplicate.request(&t, REPO, &prior, Some(&other)).is_err());
    assert!(!duplicate.confirmed(&prior, &closed));
    closed["state_reason"] = json!("duplicate");
    assert!(duplicate.confirmed(&prior, &closed));
}

tokio::task_local! {static WRITES:std::cell::Cell<usize>;}
pub(super) async fn run(request: Request) -> Result<String, &'static str> {
    let args = request.args;
    let raw = match args[3].as_str() {
        "user" => viewer(),
        "repos/acme/app/issues/7" => item(false, 7),
        "repos/acme/app/issues/8" => item(false, 8),
        "-X" => {
            WRITES.with(|c| c.set(c.get() + 1));
            let body: Value = serde_json::from_slice(&request.stdin.unwrap()).unwrap();
            let mut result = item(false, 7);
            result["title"] = body["title"].clone();
            result
        }
        "--repo" => {
            WRITES.with(|c| c.set(c.get() + 1));
            return Err("lost reply");
        }
        _ => panic!("unexpected API call"),
    };
    Ok(raw.to_string())
}
#[tokio::test]
async fn validates_origin_account_and_revision_before_a_non_replayed_request() {
    use crate::agents::run_control::windows::note_window;
    use crate::app::runtime::MistyRuntime;
    use tauri::Manager;
    let dir = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(
        dir.path().to_path_buf(),
    )));
    let label = "window-49173";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let window = || app.get_webview(label).unwrap();
    let store = app.state::<MistyRuntime>().environment.store();
    let root = dir.path().join("repo");
    let repo = git2::Repository::init(&root).unwrap();
    repo.remote("origin", "https://github.com/acme/app.git")
        .unwrap();
    let folder = root.canonicalize().unwrap().to_string_lossy().into_owned();
    crate::engines::store::add_project(&store, "owner", &folder).unwrap();
    let t = || Target {
        folder: folder.clone(),
        ..target(false, 7)
    };
    WRITES
        .scope(Default::default(), async {
            note_window(label, "wrong");
            assert!(repo_tracker_details(window(), t(), None).await.is_err());
            note_window(label, "owner");
            let old = repo_tracker_details(window(), t(), None).await.unwrap();
            let duplicate = repo_tracker_details(window(), t(), Some(8)).await.unwrap();
            let update = || Update {
                viewer: old.viewer.clone(),
                revision: old.revision.clone(),
                operation: Operation::Edit {
                    title: Some("New title".into()),
                    body: None,
                },
            };
            assert!(repo_tracker_update_details(
                window(),
                t(),
                Update {
                    revision: "stale".into(),
                    ..update()
                }
            )
            .await
            .is_err());
            let mut wrong = update();
            wrong.viewer.id += 1;
            assert!(repo_tracker_update_details(window(), t(), wrong)
                .await
                .is_err());
            assert_eq!(WRITES.with(|c| c.get()), 0);
            repo_tracker_update_details(window(), t(), update())
                .await
                .unwrap();
            assert_eq!(WRITES.with(|c| c.get()), 1);
            let close = Update {
                operation: Operation::Duplicate {
                    number: 8,
                    revision: duplicate.revision,
                },
                ..update()
            };
            assert_eq!(
                repo_tracker_update_details(window(), t(), close)
                    .await
                    .unwrap_err(),
                UNCONFIRMED
            );
            repo.remote_set_url("origin", "https://github.com/other/app")
                .unwrap();
            assert!(repo_tracker_update_details(window(), t(), update())
                .await
                .is_err());
            assert_eq!(WRITES.with(|c| c.get()), 2);
        })
        .await;
}
