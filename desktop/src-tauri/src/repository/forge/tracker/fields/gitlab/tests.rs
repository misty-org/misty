use super::super::details::{repo_tracker_details, repo_tracker_update_details};
use super::*;
use serde::de::DeserializeOwned;

pub(super) fn target(mr: bool) -> Target {
    let remote = "https://gitlab.com/team/tools/app";
    Target {
        remote: remote.into(),
        url: format!(
            "{remote}/-/{}/3",
            if mr { "merge_requests" } else { "issues" }
        ),
        folder: String::new(),
        account: "me".into(),
        number: 3,
        head_sha: mr.then(|| "a".repeat(40)),
    }
}
pub(super) fn item(mr: bool) -> Value {
    let t = target(mr);
    json!({"iid":3,"id":551,"sha":t.head_sha,"title":"Work","description":"Text","web_url":t.url,
        "state":"opened","updated_at":"2026-01-01","labels":["old"],"assignees":[person(1)]})
}
pub(super) fn person(id: u64) -> Value {
    json!({"id":id,"username":format!("dev-{id}")})
}

#[test]
fn verifies_iid_url_revision_and_candidate_shapes() {
    for mr in [false, true] {
        let t = target(mr);
        let val = item(mr);
        let ok = checked(&t, &val).unwrap();
        assert_eq!(ok["body"], "Text");
        assert_eq!(ok["state"], "open");
        assert!(checked(&t, &item(!mr)).is_err());
        for (k, v) in [
            ("iid", json!(4)),
            ("web_url", json!("https://other.invalid/-/issues/3")),
            ("sha", json!("wrong")),
            ("updated_at", json!(null)),
        ] {
            let mut raw = val.clone();
            raw[k] = v;
            assert!(checked(&t, &raw).is_err());
        }
        assert_eq!(allowed(&t, Field::Assignees), !mr);
    }
    let label = entries(Field::Labels, &json!([{"id":7,"name":"docs"}]), true).unwrap();
    assert_eq!(
        label,
        entries(Field::Labels, &json!(["docs"]), false).unwrap()
    );
    assert!(entries(Field::Labels, &json!(["docs,bug"]), false).is_err());
    assert!(entries(
        Field::Assignees,
        &json!([{"id":7,"username":"-other"}]),
        true
    )
    .is_err());
    assert!(!supported_version("glab 1.21.9"));
    assert!(!supported_version("unverified"));
    assert!(supported_version("glab 1.22.0"));
}

#[derive(Default)]
struct Host {
    writes: Vec<Value>,
    assigned: bool,
    lost: bool,
}
tokio::task_local! {static HOST:std::cell::RefCell<Host>;}
pub(super) async fn glab(args: &[&str], input: Option<Vec<u8>>) -> Result<String, &'static str> {
    if args == ["--version"] {
        return Ok("glab 1.55.0".into());
    }
    if args[0] == "issue" {
        assert_eq!(
            args,
            [
                "issue",
                "update",
                "3",
                "-R",
                "https://gitlab.com/team/tools/app",
                "--assignee=+dev-2"
            ]
        );
        HOST.with(|h| {
            let mut state = h.borrow_mut();
            state.assigned = true;
            state.writes.push(json!(args));
        });
        return Ok("updated".into());
    }
    assert_eq!(args[..3], ["api", "--hostname", "gitlab.com"]);
    let base = "projects/team%2Ftools%2Fapp/";
    if args.iter().any(|v| v.contains("/discussions")) {
        return super::discussions::tests::api(args, input);
    }
    let mut response = match args[3] {
        "user" => person(7),
        "-X" => {
            assert_eq!(args[4], "PUT");
            assert!(args[5].starts_with(base));
            assert_eq!(
                &args[6..],
                ["-H", "Content-Type: application/json", "--input", "-"]
            );
            let patch: Value = serde_json::from_slice(&input.unwrap()).unwrap();
            let lost = HOST.with(|h| {
                let mut state = h.borrow_mut();
                state.writes.push(patch.clone());
                state.lost
            });
            if lost {
                return Err("lost response");
            }
            let mut v = item(args[5].contains("merge_requests"));
            if !patch["add_labels"].is_null() {
                v["labels"] = json!(["old", patch["add_labels"]])
            }
            if !patch["description"].is_null() {
                v["description"] = patch["description"].clone()
            }
            if patch["state_event"] == "close" {
                v["state"] = json!("closed")
            }
            v
        }
        path => match path.strip_prefix(base).unwrap() {
            "issues/3" => item(false),
            "merge_requests/3" => {
                let mut v = item(true);
                v["diff_refs"] = json!({"start_sha":"b".repeat(40),"base_sha":"c".repeat(40),"head_sha":"a".repeat(40)});
                v
            }
            "merge_requests/3/diffs?per_page=50&page=1" => {
                json!([{"new_path":"new.rs","old_path":"old.rs","diff":"@@ -7 +7,2 @@\n+new\n unchanged\n"}])
            }
            "members/all?per_page=50&page=1" => json!([person(1), person(2)]),
            "labels?per_page=50&page=1" => json!([{"id":5,"name":"docs"}]),
            other => panic!("unexpected {other}"),
        },
    };
    if response.get("assignees").is_some()
        && HOST.try_with(|h| h.borrow().assigned).unwrap_or(false)
    {
        response["assignees"] = json!([person(1), person(2)])
    }
    Ok(response.to_string())
}

fn decode<T: DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).unwrap()
}
#[tokio::test]
async fn nested_gitlab_project_confirmed_issue_and_mr_actions_use_no_credentials_or_network() {
    use crate::agents::run_control::windows::note_window;
    use crate::app::runtime::MistyRuntime;
    use tauri::Manager;
    let dir = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(dir.path().into())));
    let label = "window-49174";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = || app.get_webview(label).unwrap();
    let store = app.state::<MistyRuntime>().environment.store();
    let root = dir.path().join("repo");
    let repo = git2::Repository::init(&root).unwrap();
    repo.remote("origin", "git@gitlab.com:team/tools/app.git")
        .unwrap();
    let folder = root.canonicalize().unwrap().to_string_lossy().into_owned();
    crate::engines::store::add_project(&store, "me", &folder).unwrap();
    let t = |mr| Target {
        folder: folder.clone(),
        ..target(mr)
    };
    HOST.scope(Default::default(), async {
        note_window(label, "wrong");
        assert!(repo_tracker_details(view(), t(true), None).await.is_err());
        note_window(label, "me");
        assert!(repo_tracker_details(view(), t(false), Some(4))
            .await
            .is_err());
        assert!(repo_tracker_fields(view(), t(true), Field::Assignees, 1)
            .await
            .is_err());
        for (mr, field) in [(true, Field::Labels), (false, Field::Assignees)] {
            let page = repo_tracker_fields(view(), t(mr), field, 1).await.unwrap();
            let change = || Change {
                page: 1,
                field,
                revision: page.revision.clone(),
                viewer: page.viewer.clone(),
                expected: page.selected.clone(),
                action: Action::Add,
                value: page.candidates.last().unwrap().clone(),
            };
            let mut stale = change();
            stale.viewer.id = 65;
            assert!(repo_tracker_change_field(view(), t(mr), stale)
                .await
                .is_err());
            repo_tracker_change_field(view(), t(mr), change())
                .await
                .unwrap();
        }
        let update = |row: Value, operation: Value| {
            decode(json!({"viewer":row["viewer"],"revision":row["revision"],"operation":operation}))
        };
        let read = |mr| repo_tracker_details(view(), t(mr), None);
        let mr = serde_json::to_value(read(true).await.unwrap()).unwrap();
        let edit = || update(mr.clone(), json!({"action":"edit","body":"Changed"}));
        repo_tracker_update_details(view(), t(true), edit())
            .await
            .unwrap();
        let issue = serde_json::to_value(read(false).await.unwrap()).unwrap();
        repo_tracker_update_details(
            view(),
            t(false),
            update(issue, json!({"action":"closeIssue"})),
        )
        .await
        .unwrap();
        HOST.with(|h| h.borrow_mut().lost = true);
        assert_eq!(
            repo_tracker_update_details(view(), t(true), edit())
                .await
                .unwrap_err(),
            UNCONFIRMED
        );
        repo.remote_set_url("origin", "https://gitlab.com/other/app")
            .unwrap();
        assert!(repo_tracker_update_details(view(), t(true), edit())
            .await
            .is_err());
        HOST.with(|h| {
            let state = h.borrow();
            assert_eq!(state.writes.len(), 5);
            assert_eq!(state.writes[0], json!({"add_labels":"docs"}));
            assert_eq!(state.writes[2], json!({"description":"Changed"}));
            assert_eq!(state.writes[3], json!({"state_event":"close"}));
        });
    })
    .await;
}
