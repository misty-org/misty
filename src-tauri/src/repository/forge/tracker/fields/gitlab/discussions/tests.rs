use super::super::tests::{item, person, target};
use super::*;
use serde_json::json;

const PATH: &str = "projects/team%2Ftools%2Fapp/merge_requests/3/discussions";
const ID: &str = "1234567890abcdef1234567890abcdef12345678";

fn raw() -> Value {
    json!({"id":ID,"individual_note":false,"notes":[
        {"id":12,"noteable_id":551,"noteable_type":"MergeRequest","author":person(2),"body":"Review this",
         "position":{"head_sha":"a".repeat(40),"position_type":"text","old_line":7,"old_path":"old.rs","new_path":"new.rs"},
         "resolved":false,"resolvable":true},
        {"system":true,"body":"hidden"},
        {"id":13,"noteable_id":551,"noteable_type":"MergeRequest","author":person(4),"body":"Thanks"}
    ]})
}

#[test]
fn maps_old_side_reply_permalinks_and_ignores_private_and_system_notes() {
    let t = target(true);
    let v = person(7);
    let map = |d: &Value| thread(&t, &item(true), &v, d).unwrap();
    let mut row = raw();
    let loaded = map(&row).unwrap();
    assert_eq!(loaded["line"], 7);
    assert_eq!(loaded["left"], true);
    assert_eq!(loaded["path"], "new.rs");
    assert_eq!(loaded["outdated"], false);
    assert_eq!(loaded["comments"].as_array().unwrap().len(), 2);
    assert_eq!(loaded["comments"][1]["url"], format!("{}#note_13", t.url));
    assert_ne!(
        thread(&t, &item(true), &person(5), &row).unwrap().unwrap()["revision"],
        loaded["revision"]
    );
    row["notes"][0]["position"]["head_sha"] = json!("b".repeat(40));
    assert_eq!(map(&row).unwrap()["outdated"], true);
    row["notes"][1]["internal"] = json!(true);
    assert!(map(&row).is_none());
    row["notes"][1]["internal"] = json!(false);
    row["id"] = json!("../other");
    assert!(thread(&t, &item(true), &v, &row).is_err());
}

#[derive(Default)]
struct Host {
    writes: Vec<Value>,
    lost: bool,
    resolved: bool,
}
tokio::task_local! {static HOST:std::cell::RefCell<Host>;}
pub(in super::super) fn api(args: &[&str], input: Option<Vec<u8>>) -> Result<String, &'static str> {
    HOST.with(|host|{
        let mut state=host.borrow_mut();
        let mut row=raw();
        row["notes"][0]["resolved"]=json!(state.resolved);
        if args[3]!="-X" {
            assert_eq!(args[3],format!("{PATH}?per_page=50&page=1"));
            return Ok(json!([row]).to_string());
        }
        assert_eq!(&args[6..],["-H","Content-Type: application/json","--input","-"]);
        let change:Value=serde_json::from_slice(&input.unwrap()).unwrap();
        state.writes.push(change.clone());
        if state.lost {return Err("timeout");}
        match args[4] {
            "POST" if args[5]==PATH =>{
                let position=&change["position"];
                assert_eq!(position["old_path"],"old.rs");
                assert_eq!(position["new_path"],"new.rs");
                assert_eq!(position["new_line"],8);
                assert_eq!(position["old_line"],7);
                assert_eq!(position["base_sha"],"c".repeat(40));
                assert_eq!(position["start_sha"],"b".repeat(40));
                Ok(json!({"id":ID,"notes":[{"id":19,"noteable_id":551,"noteable_type":"MergeRequest","author":person(7),"body":change["body"],"position":position}]}).to_string())
            },
            "POST"=>{
                assert_eq!(args[5],format!("{PATH}/{ID}/notes"));
                Ok(json!({"id":15,"author":person(7),"noteable_iid":3,"noteable_type":"MergeRequest","body":change["body"]}).to_string())
            },
            "PUT"=>{
                assert_eq!(args[5],format!("{PATH}/{ID}"));
                state.resolved=change["resolved"].as_bool().unwrap();
                row["notes"][0]["resolved"]=json!(state.resolved);
                Ok(row.to_string())
            }
            _=>panic!("unexpected request")
        }
    })
}

#[tokio::test]
async fn exact_target_and_revision_change_once_without_retry_or_quick_actions() {
    use crate::agents::run_control::windows::note_window;
    use crate::app::runtime::MistyRuntime;
    use tauri::Manager;
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(dir.path().into())));
    let label = "window-49175";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = || app.get_webview(label).unwrap();
    let root = dir.path().join("repo");
    let repo = git2::Repository::init(&root).unwrap();
    repo.remote("origin", "git@gitlab.com:team/tools/app.git")
        .unwrap();
    let folder = root.canonicalize().unwrap().to_string_lossy().into_owned();
    let store = app.state::<MistyRuntime>().environment.store();
    crate::engines::store::add_project(&store, "me", &folder).unwrap();
    let t = || Target {
        folder: folder.clone(),
        ..target(true)
    };
    HOST.scope(Default::default(), async {
        note_window(label, "other");
        assert!(repo_gitlab_discussions(view(), t(), 1).await.is_err());
        note_window(label, "me");
        assert!(repo_gitlab_discussions(view(), t(), 101).await.is_err());
        let rev = |v: Value| v["threads"][0]["revision"].as_str().unwrap().to_owned();
        let sig = rev(repo_gitlab_discussions(view(), t(), 1).await.unwrap());
        let apply = |r: &str, action| {
            repo_gitlab_discussion_action(
                view(),
                t(),
                1,
                ThreadChange {
                    id: ID.into(),
                    revision: r.into(),
                    action,
                },
            )
        };
        let reply = |text: &str| ThreadAction::Reply { body: text.into() };
        assert!(apply(&sig, reply("Thanks\n /merge")).await.is_err());
        assert!(apply("forged", reply("Thanks")).await.is_err());
        let mut other = t();
        other.head_sha = Some("d".repeat(40));
        assert!(repo_gitlab_discussions(view(), other, 1).await.is_err());
        apply(&sig, reply("@file --title {repo}")).await.unwrap();
        apply(&sig, ThreadAction::Resolve).await.unwrap();
        assert!(apply(&sig, ThreadAction::Reopen).await.is_err());
        let new = rev(repo_gitlab_discussions(view(), t(), 1).await.unwrap());
        apply(&new, ThreadAction::Reopen).await.unwrap();
        let files = lines::repo_gitlab_review_files(view(), t(), 1)
            .await
            .unwrap();
        let draft = |file: &str, revision: &str| {
            serde_json::from_value(
                json!({"path":file,"left":false,"line":8,"body":"Example","revision":revision}),
            )
            .unwrap()
        };
        let stamp = files["files"][0]["revision"].as_str().unwrap();
        assert!(
            lines::repo_gitlab_line_comment(view(), t(), 1, draft("new.rs", "old"))
                .await
                .is_err()
        );
        assert!(
            lines::repo_gitlab_line_comment(view(), t(), 1, draft("../old.rs", stamp))
                .await
                .is_err()
        );
        let posted = lines::repo_gitlab_line_comment(view(), t(), 1, draft("new.rs", stamp))
            .await
            .unwrap();
        assert_eq!(posted["id"], "19");
        HOST.with(|h| h.borrow_mut().lost = true);
        assert_eq!(apply(&sig, reply("check")).await.unwrap_err(), UNKNOWN);
        repo.remote_set_url("origin", "https://gitlab.com/other/app")
            .unwrap();
        assert!(apply(&sig, reply("check")).await.is_err());
        HOST.with(|h| {
            let state = h.borrow();
            assert_eq!(state.writes.len(), 5);
            assert_eq!(state.writes[0], json!({"body":"@file --title {repo}"}));
        });
    })
    .await;
}
