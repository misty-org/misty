use super::*;
use serde_json::json;
fn target(pr: bool) -> Target {
    let remote = "https://github.com/acme/app";
    let page = if pr { "pull" } else { "issues" };
    Target {
        account: "owner".into(),
        folder: String::new(),
        remote: remote.into(),
        number: 7,
        url: format!("{remote}/{page}/7"),
        head_sha: pr.then(|| "a".repeat(40)),
    }
}
fn user(n: u64) -> Value {
    json!({"id":n,"login":format!("dev-{n}")})
}
fn tag(n: u64) -> Value {
    json!({"id":n,"name":format!("api/ui, release #{n}")})
}
fn item(pr: bool) -> Value {
    let t = target(pr);
    json!({"number":t.number,"html_url":t.url,"head":{"sha":t.head_sha},
        "state":"open","updated_at":"2026-01-01T12:34:56Z","labels":[tag(1)],"assignees":[user(1)]})
}
fn make(field: Field, action: Action) -> Change {
    let (revision, expected) = field.state(&target(false), &item(false)).unwrap();
    let id = if matches!(action, Action::Add) { 2 } else { 1 };
    let entry = match field {
        Field::Labels => tag(id),
        Field::Assignees => user(id),
    };
    Change {
        viewer: Field::Assignees.entry(&user(3)).unwrap(),
        field,
        action,
        page: 1,
        expected,
        revision,
        value: field.entry(&entry).unwrap(),
    }
}
#[test]
fn only_sends_single_confirmed_values_never_replacement_lists() {
    let repo = "repos/acme/app";
    for pr in [true, false] {
        let t = target(pr);
        for field in [Field::Labels, Field::Assignees] {
            for action in [Action::Add, Action::Remove] {
                let c = make(field, action);
                let args = c
                    .request(
                        repo,
                        &t,
                        &item(pr),
                        &user(3),
                        std::slice::from_ref(&c.value),
                    )
                    .unwrap();
                assert_eq!(&args[0..4], ["api", "--hostname", "github.com", "-X"]);
                match (field, action) {
                    (Field::Labels, Action::Add) => assert_eq!(
                        &args[4..],
                        [
                            "POST",
                            "repos/acme/app/issues/7/labels",
                            "-f",
                            "labels[]=api/ui, release #2"
                        ]
                    ),
                    (Field::Labels, Action::Remove) => assert_eq!(
                        &args[4..],
                        [
                            "DELETE",
                            "repos/acme/app/issues/7/labels/api%2Fui%2C%20release%20%231"
                        ]
                    ),
                    (Field::Assignees, action) => assert_eq!(
                        &args[4..],
                        if matches!(action, Action::Add) {
                            [
                                "POST",
                                "repos/acme/app/issues/7/assignees",
                                "-f",
                                "assignees[]=dev-2",
                            ]
                        } else {
                            [
                                "DELETE",
                                "repos/acme/app/issues/7/assignees",
                                "-f",
                                "assignees[]=dev-1",
                            ]
                        }
                    ),
                }
                let rows = if matches!(action, Action::Add) {
                    json!([c.value.clone()])
                } else {
                    json!([])
                };
                match field {
                    Field::Labels => assert!(c.confirmed(&t, &rows)),
                    Field::Assignees => assert!(c.confirmed(
                        &t,
                        &json!({"number":7,"html_url":t.url,
                        "assignees": if matches!(action,Action::Add){vec![user(2)]}else{vec![]}})
                    )),
                }
                assert!(!c.confirmed(&t, &Value::Null));
            }
        }
    }
}

#[test]
fn refuses_wrong_kind_revision_head_viewer_values_and_replayed_selections() {
    let c = make(Field::Labels, Action::Add);
    let ask = |state: Value, viewer: Value| {
        c.request(
            "repos/acme/app",
            &target(true),
            &state,
            &viewer,
            std::slice::from_ref(&c.value),
        )
    };
    assert!(ask(item(false), user(3)).is_err());
    assert!(ask(item(true), user(4)).is_err());
    for (k, v) in [
        ("state", json!("closed")),
        ("number", json!(9)),
        ("updated_at", json!("stale")),
        ("labels", json!([tag(2)])),
        ("head", json!({"sha":"a"})),
        ("html_url", json!("https://github.com/elsewhere/app/pull/7")),
    ] {
        let mut changed = item(true);
        changed[k] = v;
        assert!(ask(changed, user(3)).is_err());
    }
    assert!(c
        .request("repos/acme/app", &target(true), &item(true), &user(3), &[])
        .is_err());
    let mut issue = item(false);
    issue["pull_request"] = json!({});
    assert!(Field::Labels.state(&target(false), &issue).is_err());
    assert!(target(true).validate("github.com/elsewhere/app").is_err());
    assert!(target(false).validate("gitlab.com/acme/app").is_err());
    for name in ["", "..", ".", "\n", "bad\u{0}name"] {
        assert!(Field::Labels.entry(&json!({"id":1,"name":name})).is_err());
    }
}

tokio::task_local! {static CALLS: std::cell::RefCell<Vec<Vec<String>>>;}

pub(super) async fn cli(program: &str, args: &[&str], cwd: &Path) -> Result<String, &'static str> {
    assert_eq!(cwd, neutral_dir().unwrap());
    assert_eq!(program, "gh");
    assert_eq!(&args[..3], ["api", "--hostname", "github.com"]);
    CALLS.with(|c| {
        c.borrow_mut()
            .push(args.iter().map(|s| s.to_string()).collect())
    });
    let response = match args[3] {
        "user" => user(3),
        "repos/acme/app/issues/7" => item(false),
        "repos/acme/app/labels?per_page=50&page=1" => json!([tag(1), tag(2)]),
        "-X" => return Err("lost acknowledgement"),
        _ => panic!("unexpected API call"),
    };
    Ok(response.to_string())
}

#[tokio::test]
async fn actual_handlers_deny_cross_window_and_origin_changes_and_never_replay_a_lost_write() {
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
    let label = "window-49172";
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
        ..target(false)
    };
    CALLS
        .scope(Default::default(), async {
            note_window(label, "wrong");
            assert!(repo_tracker_fields(window(), t(), Field::Labels, 1)
                .await
                .is_err());
            note_window(label, "owner");
            for page in [0, LAST + 1] {
                assert!(repo_tracker_fields(window(), t(), Field::Labels, page)
                    .await
                    .is_err());
            }
            assert!(CALLS.with(|c| c.borrow().is_empty()));
            let page = repo_tracker_fields(window(), t(), Field::Labels, 1)
                .await
                .unwrap();
            assert_eq!(page.candidates.len(), 2);
            let change = || make(Field::Labels, Action::Add);
            assert_eq!(
                repo_tracker_change_field(window(), t(), change())
                    .await
                    .unwrap_err(),
                UNCONFIRMED
            );
            repo.remote_set_url("origin", "https://github.com/elsewhere/app")
                .unwrap();
            assert!(repo_tracker_change_field(window(), t(), change())
                .await
                .is_err());
            assert_eq!(
                CALLS.with(|c| c.borrow().iter().filter(|args| args[3] == "-X").count()),
                1
            );
        })
        .await;
}
