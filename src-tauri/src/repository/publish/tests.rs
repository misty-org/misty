//! Adapted from SourceControlRepositoryService.test.ts. The provider
//! boundary is replaced. The checkout, window registry and database are real.
use super::*;
use crate::engines::store;
use serde_json::{json, Value};
use std::cell::Cell;

const LABEL: &str = "window-59520";
const SERVER: &str = "https://local|local-user";
const ACCOUNT: &str = "local-user";

tokio::task_local! { static WRITES:Cell<u32>; }
pub(super) fn request(
    provider: Provider,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    assert_eq!(provider, Provider::Github);
    match path {
        "user" => {
            assert!(body.is_none());
            Ok(json!({"login":"alice"}))
        }
        "user/repos" => {
            WRITES.with(|w| w.set(w.get() + 1));
            let payload = body.unwrap();
            assert_eq!(payload["private"], true);
            let name = payload["name"].as_str().unwrap();
            match name {
                "lost" => return Err("private error".into()),
                "switched" => app_windows::set_scope("https://local|changed"),
                "review" => {}
                _ => panic!("unexpected publication"),
            }
            Ok(
                json!({"id":123,"owner":{"login":"alice"},"private":true,"full_name":format!("alice/{name}"),"html_url":format!("https://github.com/alice/{name}")}),
            )
        }
        _ => panic!("unexpected endpoint"),
    }
}

#[test]
fn publishing_requires_one_owned_personal_space_even_when_the_window_is_current() {
    let spaces: Memberships = serde_json::from_value(json!({"spaces":[
        {"id":"team","owner_user_id":ACCOUNT},
        {"id":"another","owner_user_id":"else","is_personal":true},
        {"id":"mine","owner_user_id":ACCOUNT,"is_personal":true},
        {"id":"duplicate","owner_user_id":ACCOUNT,"is_personal":true},
        {"id":"duplicate","owner_user_id":ACCOUNT}
    ]}))
    .unwrap();
    for id in ["team", "another", "duplicate", "missing"] {
        assert!(!spaces.owns(id, ACCOUNT));
    }
    assert!(spaces.owns("mine", ACCOUNT));
}

#[test]
fn only_literal_account_repository_and_remote_names_are_accepted() {
    for name in [
        "",
        "-other",
        ".git",
        "x.GiT",
        "../project",
        "org/project",
        "one..two",
        "x.",
        "a:b",
        "mal\nformed",
        "a b",
        "?",
        "x@host",
        "🔒",
    ] {
        assert!(!valid_slug(name), "{name}");
        assert!(!valid_remote(name), "{name}");
    }
    assert!(valid_slug("safe_name.2"));
    assert!(valid_remote("upstream_1"));
    assert!(!valid_slug(&"z".repeat(101)));
    assert!(!valid_remote(&"z".repeat(64)));
    assert!(serde_json::from_str::<Visibility>("\"internal\"").is_err());
    assert!(serde_json::from_str::<Protocol>("\"file\"").is_err());
    assert!(serde_json::from_str::<Provider>("\"custom\"").is_err());
}

#[tokio::test]
async fn publishing_revalidates_before_creation_preserves_partial_results_and_never_pushes_an_unborn_branch(
) {
    let _serial = app_windows::TEST_WINDOWS.lock().await;
    struct Restore(String);
    impl Drop for Restore {
        fn drop(&mut self) {
            app_windows::forget_current(LABEL);
            app_windows::set_scope(&self.0);
        }
    }
    let _restore = Restore(app_windows::current_scope());
    app_windows::set_scope(SERVER);
    let data = tempfile::tempdir().unwrap();
    let checkout = tempfile::tempdir().unwrap();
    let root = checkout.path().canonicalize().unwrap();
    let folder = root.to_string_lossy().into_owned();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(
        data.path().to_owned(),
    )));
    tauri::WebviewWindowBuilder::new(&app, LABEL, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = || app.get_webview(LABEL).unwrap();
    let db = app.state::<MistyRuntime>().environment.store();
    let window = || {
        crate::agents::run_control::windows::note_window(LABEL, ACCOUNT);
        app_windows::set_current(
            LABEL,
            app_windows::WindowState {
                profile: "guest".into(),
                window_id: "primary".into(),
                space: Some("mine".into()),
            },
        );
    };
    window();
    let repo = git2::Repository::init(&root).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let read = |space: &str| {
        repo_publish_host(
            view(),
            ACCOUNT.into(),
            folder.clone(),
            "guest".into(),
            "primary".into(),
            space.into(),
            Provider::Github,
        )
    };
    let write = |expected: Review, name: &str| {
        repo_publish_repository(
            view(),
            ACCOUNT.into(),
            folder.clone(),
            "guest".into(),
            "primary".into(),
            "mine".into(),
            expected,
            name.into(),
            Visibility::Private,
            Protocol::Ssh,
            "origin".into(),
        )
    };
    assert!(read("mine").await.is_err());
    store::add_project(&db, ACCOUNT, &folder).unwrap();
    assert!(read("else").await.is_err());
    let initial = read("mine").await.unwrap();
    assert_eq!(initial.head, None);
    assert_eq!(initial.viewer, "alice");
    WRITES
        .scope(Cell::new(0), async {
            let mut stale = initial.clone();
            stale.viewer = "someone".into();
            assert!(write(stale, "review").await.is_err());
            repo.set_head("refs/heads/another").unwrap();
            assert!(write(initial.clone(), "review").await.is_err());
            repo.set_head("refs/heads/main").unwrap();
            assert!(write(initial.clone(), "../../../name").await.is_err());
            store::remove_project(&db, ACCOUNT, &folder).unwrap();
            assert!(write(initial.clone(), "review").await.is_err());
            store::add_project(&db, ACCOUNT, &folder).unwrap();
            assert_eq!(WRITES.with(Cell::get), 0);
            assert_eq!(
                write(initial.clone(), "lost").await.unwrap().status,
                Status::Unconfirmed
            );
            assert_eq!(WRITES.with(Cell::get), 1);
            assert!(repo.remotes().unwrap().is_empty());
            assert_eq!(
                write(initial.clone(), "switched").await.unwrap().status,
                Status::Created
            );
            assert!(repo.remotes().unwrap().is_empty());
            app_windows::set_scope(SERVER);
            window();
            let done = write(initial.clone(), "review").await.unwrap();
            assert_eq!(done.status, Status::RemoteAdded);
            assert_eq!(done.url, "https://github.com/alice/review");
            assert_eq!(done.remote_url, "git@github.com:alice/review.git");
            assert_eq!(
                repo.find_remote("origin").unwrap().url(),
                Some(done.remote_url.as_str())
            );
            assert!(write(initial, "review").await.is_err());
            assert_eq!(WRITES.with(Cell::get), 3);
        })
        .await;
}
