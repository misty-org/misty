use super::*;
const LINK: &str = "https://github.com/team/repo/pull/4";
pub(super) fn fixture() -> Value {
    json!({"data":{"viewer":{"id":"gh-A","login":"lee"},"repository":{"pullRequest":{
        "url":LINK,"headRefOid":"a".repeat(40),"reviewThreads":{"pageInfo":{"hasNextPage":false},"nodes":[
             {"id":"thread-A","comments":{"nodes":[{"databaseId":9,"id":"node-9","body":"before","path":"a.rs","reactionGroups":[]},
                {"databaseId":10,"id":"node-10","body":"Follow up","path":"a.rs","reactionGroups":[
                     {"content":"ROCKET","reactors":{"totalCount":2},"viewerHasReacted":true},
                     {"content":"THUMBS_UP","reactors":{"totalCount":3},"viewerHasReacted":false}
                ]}]}}
        ]}
    }}}})
}
pub(super) fn target() -> Target {
    Target {
        number: 4,
        url: LINK.into(),
        head_sha: "a".repeat(40),
        cursor: Some("page2".into()),
    }
}
fn change() -> Reaction {
    let page = read_page(&fixture(), &target()).unwrap();
    let meta = &page["threads"][0]["comments"][1]["reactions"];
    assert_eq!(meta["items"][0]["content"], "+1");
    assert_eq!(meta["items"][1]["content"], "rocket");
    assert_eq!(meta["viewer"], "lee");
    Reaction {
        thread_id: "thread-A".into(),
        comment_id: "10".into(),
        revision: meta["revision"].as_str().unwrap().to_owned(),
        content: "+1".into(),
        reacted: true,
    }
}

#[test]
fn verifies_viewer_head_subject_body_thread_and_intent() {
    let before = fixture();
    assert_eq!(subject(&before, &target(), &change()).unwrap(), "node-10");
    for pointer in [
        "/data/viewer/id",
        "/data/repository/pullRequest/headRefOid",
        "/data/repository/pullRequest/reviewThreads/nodes/0/id",
        "/data/repository/pullRequest/reviewThreads/nodes/0/comments/nodes/1/id",
        "/data/repository/pullRequest/reviewThreads/nodes/0/comments/nodes/1/body",
    ] {
        let mut after = before.clone();
        *after.pointer_mut(pointer).unwrap() = json!("changed");
        assert!(subject(&after, &target(), &change()).is_err());
    }
    let stale = Reaction {
        comment_id: "9".into(),
        ..change()
    };
    assert!(subject(&before, &target(), &stale).is_err());
    let stale = Reaction {
        reacted: false,
        ..change()
    };
    assert!(subject(&before, &target(), &stale).is_err());
    let stale = Reaction {
        content: "rocket".into(),
        ..change()
    };
    assert!(subject(&before, &target(), &stale).is_err());
}

#[derive(Default)]
struct Host {
    writes: Vec<Value>,
    lost: bool,
}
tokio::task_local! {static HOST:std::cell::RefCell<Host>;}
pub(super) async fn graphql(query: &str, variables: Value) -> Result<Value, String> {
    if !query.starts_with("mutation") {
        assert_eq!(
            variables,
            json!({"owner":"team","repo":"repo","pr":4,"cursor":"page2"})
        );
        assert!(query.contains("viewerHasReacted"));
        return Ok(fixture());
    }
    assert_eq!(variables["subjectId"], "node-10");
    let op = if query.contains("addReaction") {
        assert_eq!(variables["content"], "THUMBS_UP");
        "addReaction"
    } else {
        assert!(query.contains("removeReaction"));
        assert_eq!(variables["content"], "ROCKET");
        "removeReaction"
    };
    HOST.with(|h| {
        let mut host = h.borrow_mut();
        host.writes.push(variables);
        if host.lost {
            return Err("connection failed".into());
        }
        Ok(json!({"data":{(op):{"subject":{"id":"node-10"}}}}))
    })
}

#[tokio::test]
async fn reactions_recheck_origin_and_never_retry_lost_writes() {
    use crate::agents::run_control::windows::note_window;
    use crate::app::runtime::MistyRuntime;
    use tauri::Manager;
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(dir.path().into())));
    let label = "window-49349";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let root = dir.path().join("repo");
    let repo = git2::Repository::init(&root).unwrap();
    repo.remote("origin", "git@github.com:team/repo.git")
        .unwrap();
    let folder = root.canonicalize().unwrap().to_string_lossy().into_owned();
    let store = app.state::<MistyRuntime>().environment.store();
    crate::engines::store::add_project(&store, "me", &folder).unwrap();
    let apply = |c| {
        repo_pr_reaction(
            app.get_webview(label).unwrap(),
            folder.clone(),
            "me".into(),
            "https://github.com/team/repo".into(),
            target(),
            c,
        )
    };
    HOST.scope(Default::default(), async {
        note_window(label, "other");
        assert!(apply(change()).await.is_err());
        note_window(label, "me");
        assert!(apply(Reaction {
            content: "coauthor".into(),
            ..change()
        })
        .await
        .is_err());
        apply(change()).await.unwrap();
        apply(Reaction {
            content: "rocket".into(),
            reacted: false,
            ..change()
        })
        .await
        .unwrap();
        HOST.with(|h| h.borrow_mut().lost = true);
        assert_eq!(apply(change()).await.unwrap_err(), UNKNOWN);
        repo.remote_set_url("origin", "https://github.com/other/repo")
            .unwrap();
        assert!(apply(change()).await.is_err());
        HOST.with(|h| assert_eq!(h.borrow().writes.len(), 3));
    })
    .await;
}
