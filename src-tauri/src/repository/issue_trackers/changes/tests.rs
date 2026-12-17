use super::*;
use crate::{
    agents::run_control::windows::note_window,
    browser::app_windows::{forget_current, set_current, WindowState},
};
use tauri::Manager;

#[derive(Default)]
struct Mock {
    writes: Vec<Value>,
    other: bool,
    changed: bool,
    lost: bool,
    fields: Option<Value>,
    workflow_changed: bool,
    wrong_state: bool,
}
tokio::task_local! {static MOCK:std::cell::RefCell<Mock>;}

pub(super) fn respond(req: reqwest::Request, empty: bool) -> Result<Value, String> {
    let address = req.url().as_str();
    assert!(!address.contains("fake-key"));
    let body = req
        .body()
        .and_then(reqwest::Body::as_bytes)
        .map(|v| serde_json::from_slice::<Value>(v).unwrap())
        .unwrap_or(Value::Null);
    MOCK.with(|m|{
        let mut host=m.borrow_mut();
        let actor=if host.other{"other"}else{"person"};
        let updated=if host.changed{"new"}else{"old"};
        if address=="https://api.linear.app/graphql"{
            assert_eq!(req.method(),reqwest::Method::POST);
            assert_eq!(req.headers()["authorization"],"lin_api_fake-key");
            let viewer=json!({"id":actor,"displayName":"Viewer"});
            let team=json!({"id":"team-1","key":"DEV","name":"Product"});
            let variables=&body["variables"];
            let op=body["query"].as_str().unwrap();
            if op.starts_with("query MistyTeam"){
                if variables["after"].is_null() {
                    return Ok(json!({"data":{"viewer":viewer,"teams":{"nodes":[],"pageInfo":{"hasNextPage":true,"endCursor":"next"}}}}));
                }
                assert_eq!(variables["after"],"next");
                return Ok(json!({"data":{"viewer":viewer,"teams":{"nodes":[team]}}}));
            }
            if op.starts_with("query MistyEdit"){
                assert_eq!(variables["id"],"linear-1");
                return Ok(json!({"data":{"viewer":viewer,"issue":{"id":"linear-1","identifier":"DEV-9","team":team,
                    "state":{"id":"current"},"title":"Old","description":"Markdown","priority":2,"updatedAt":updated}}}));
            }
            if op.starts_with("query TeamStates") {
                assert_eq!(variables["id"],"team-1");
                let states=if variables["after"].is_null() {
                    json!({"nodes":[{"id":"done","name":"Done","position":9}],"pageInfo":{"hasNextPage":true,"endCursor":"2"}})
                } else {
                    assert_eq!(variables["after"],"2");
                    json!({"nodes":[{"id":"current","name":"Open","position":1},{"id":"doing","name":if host.workflow_changed{"Renamed"}else{"Doing"},"position":3}],"pageInfo":{"hasNextPage":false}})
                };
                return Ok(json!({"data":{"viewer":viewer,"team":{"id":"team-1","states":states}}}));
            }
            assert!(op.starts_with("mutation Misty"));
            let create=op.starts_with("mutation MistyCreate");
            let input=&variables["input"];
            assert!(!op.contains("example"));
            if create {assert_eq!(input["teamId"],"team-1");}
            else {assert_eq!(variables["id"],"linear-1");}
            host.writes.push(input.clone());
            if host.lost{return Err("fake-key".into());}
            let result=json!({"success":true,"issue":{"id":if create{&input["id"]}else{&variables["id"]},
             "team":team,"identifier":if create{"DEV-10"}else{"DEV-9"},"title":input["title"].as_str().unwrap_or("Old"),
             "state":{"id":if host.wrong_state{"wrong"}else{input["stateId"].as_str().unwrap_or("current")}},
             "priority":input["priority"].as_u64().unwrap_or(2),"description":"Markdown"}});
            return Ok(json!({"data":{(if create{"issueCreate"}else{"issueUpdate"}):result}}));
        }
        let path=address.strip_prefix("https://team.atlassian.net/rest/api/3/").unwrap();
        assert_eq!(req.headers()["authorization"],"Bearer fake-key");
        let project=json!({"id":"21","key":"QA","name":"Quality"});
        match (req.method().as_str(),path) {
            ("GET","myself")=>Ok(json!({"accountId":actor,"displayName":"Viewer"})),
            ("GET","project/QA")=>Ok(project),
            ("GET","issue/createmeta/21/issuetypes?maxResults=100")=>Ok(json!({"issueTypes":[{"id":"9","name":"Bug"},{"id":"8","name":"Child","subtask":true}]})),
            ("GET","issue/44?fields=summary,description,project,updated,status")=>{
                let mut fields=json!({"summary":"Old","project":project,"updated":updated,"description":{"type":"doc","version":1,"content":[{"type":"heading"}]},"status":{"id":"1","name":"Ready"}});
                if let Some(changed)=&host.fields{
                    for (key,value) in changed.as_object().unwrap(){if key!="project"{fields[key]=value.clone();}}
                }
                Ok(json!({"id":"44","key":"QA-7","fields":fields}))
            },
            ("GET","issue/44/transitions?expand=transitions.fields")=>Ok(json!({"transitions":[
                {"id":"12","name":"Start","to":{"id":"3","name":"Active"},"fields":{},"isAvailable":!host.workflow_changed},
                {"id":"14","name":"Resolve","to":{"id":"4","name":"Closed"},"fields":{"resolution":{"required":true}}},
                {"id":"15","name":"Unlisted","to":{"id":"5","name":"Secret"}},
                {"id":"16","name":"Again","to":{"id":"1","name":"Ready"},"fields":{}}
            ]})),
            ("POST","issue/44/transitions")=>{
                assert!(empty);
                assert_eq!(body,json!({"transition":{"id":"12"}}));
                host.writes.push(body);
                if !host.wrong_state {
                    host.fields=Some(json!({"status":{"id":"3","name":"Active"}}));
                }
                Ok(Value::Null)
            },
            ("POST","issue")|("PUT","issue/44")=>{
                assert_eq!(empty,path!="issue");
                host.fields=Some(body["fields"].clone());
                host.writes.push(body["fields"].clone());
                Ok(json!({"id":"44","key":"QA-7"}))
            },
            _=>panic!("unexpected route")
        }
    })
}

fn auth(provider: &str) -> StoredTrackerAuth {
    let linear = provider == "linear";
    StoredTrackerAuth {
        connection_id: format!("mock-{provider}"),
        provider: provider.into(),
        access_token: if linear {
            "lin_api_fake-key"
        } else {
            "fake-key"
        }
        .into(),
        refresh_token: None,
        email: None,
        site_url: Some(
            if linear {
                "https://linear.app"
            } else {
                "https://team.atlassian.net"
            }
            .into(),
        ),
        cloud_id: None,
        account_name: Some("Viewer".into()),
        expires_at_ms: None,
    }
}

#[tokio::test]
async fn scoped_mutations_recheck_identity_actor_revision_and_only_write_confirmed_fields() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let label = "window-49347";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = || app.get_webview(label).unwrap();
    let scope = || json!(["issue-owner", "work", "win", "space-a"]).to_string();
    let change_space = |space: &str| {
        set_current(
            label,
            WindowState {
                profile: "work".into(),
                window_id: "win".into(),
                space: Some(space.into()),
            },
        )
    };
    note_window(label, "issue-owner");
    change_space("space-a");
    let owner = Owner::checked(&view(), &scope()).unwrap();
    let prepare = |p: &str, t: Value| {
        repo_issue_tracker_prepare(
            view(),
            scope(),
            format!("mock-{p}"),
            p.into(),
            serde_json::from_value(t).unwrap(),
        )
    };
    let apply = |p: &str, d: Value| {
        repo_issue_tracker_apply(
            view(),
            scope(),
            format!("mock-{p}"),
            p.into(),
            serde_json::from_value(d).unwrap(),
        )
    };
    let draft = |e: &Editor, t: &Value| {
        json!({"target":t,"ticket":e.ticket,"revision":e.revision,
        "title":"An example","description":e.description,"priority":e.priority.map(|_|1)})
    };
    MOCK.scope(Default::default(), async {
        owner.connect(auth("linear")).await.unwrap();
        owner.connect(auth("jira")).await.unwrap();
        let new = json!({"kind":"create","key":"DEV"});
        let edit = json!({"kind":"edit","id":"linear-1","key":"DEV-9"});
        let new_jira = json!({"kind":"create","key":"QA"});
        let edit_jira = json!({"kind":"edit","id":"44","key":"QA-7"});
        assert!(
            prepare("jira", json!({"kind":"edit","key":"QA-7","id":"../auth"}))
                .await
                .is_err()
        );
        let e = prepare("linear", new.clone()).await.unwrap();
        assert!(!serde_json::to_string(&e).unwrap().contains("fake-key"));
        let mut first = draft(&e, &new);
        first["description"] = json!("Markdown");
        assert_eq!(apply("linear", first.clone()).await.unwrap(), "DEV-10");
        assert!(apply("linear", first).await.is_err());
        for flag in ["person", "revision", "scope"] {
            let change = draft(&prepare("linear", edit.clone()).await.unwrap(), &edit);
            MOCK.with(|m| {
                m.borrow_mut().other = flag == "person";
                m.borrow_mut().changed = flag == "revision";
            });
            if flag == "scope" {
                change_space("space-b");
            }
            assert!(apply("linear", change).await.is_err());
            change_space("space-a");
            MOCK.with(|m| {
                m.borrow_mut().other = false;
                m.borrow_mut().changed = false;
            });
        }
        let edit_change = draft(&prepare("linear", edit.clone()).await.unwrap(), &edit);
        assert_eq!(apply("linear", edit_change).await.unwrap(), "DEV-9");
        let jira = prepare("jira", new_jira.clone()).await.unwrap();
        assert_eq!(jira.types.len(), 1);
        let mut valid = draft(&jira, &new_jira);
        valid["issueType"] = json!("9");
        valid["description"] = json!("First\nSecond");
        assert_eq!(apply("jira", valid).await.unwrap(), "QA-7");
        MOCK.with(|m| m.borrow_mut().fields = None);
        let rich = prepare("jira", edit_jira.clone()).await.unwrap();
        assert!(rich.description.is_none());
        let mut invalid = draft(&rich, &edit_jira);
        invalid["description"] = json!("flattened");
        assert!(apply("jira", invalid).await.is_err());
        let rename = draft(
            &prepare("jira", edit_jira.clone()).await.unwrap(),
            &edit_jira,
        );
        assert_eq!(apply("jira", rename).await.unwrap(), "QA-7");
        MOCK.with(|m| m.borrow_mut().lost = true);
        let lost = draft(&prepare("linear", edit.clone()).await.unwrap(), &edit);
        assert_eq!(apply("linear", lost.clone()).await.unwrap_err(), UNKNOWN);
        assert!(apply("linear", lost).await.is_err());
        MOCK.with(|m| {
            let host = m.borrow();
            assert_eq!(host.writes.len(), 5);
            assert_eq!(host.writes[1], json!({"title":"An example","priority":1}));
            assert_eq!(host.writes[2]["issuetype"]["id"], "9");
            assert_eq!(
                host.writes[2]["description"]["content"][1]["content"][0]["text"],
                "Second"
            );
            assert_eq!(host.writes[3], json!({"summary":"An example"}));
        });
    })
    .await;
    forget_current(label);
}

#[tokio::test]
async fn scoped_transitions_check_live_options_stale_choices_readback_and_no_repeat() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let label = "window-49348";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = || app.get_webview(label).unwrap();
    let scope = || json!(["issue-mover", "work", "win", "space-a"]).to_string();
    note_window(label, "issue-mover");
    set_current(
        label,
        WindowState {
            profile: "work".into(),
            window_id: "win".into(),
            space: Some("space-a".into()),
        },
    );
    let owner = Owner::checked(&view(), &scope()).unwrap();

    for (p, target, move_id, invalid, key) in [
        (
            "linear",
            json!({"kind":"edit","id":"linear-1","key":"DEV-9"}),
            "doing",
            "current",
            "DEV-9",
        ),
        (
            "jira",
            json!({"kind":"edit","id":"44","key":"QA-7"}),
            "12",
            "14",
            "QA-7",
        ),
    ] {
        MOCK.scope(Default::default(), async {
            owner.connect(auth(p)).await.unwrap();
            let prepare=|| repo_issue_tracker_prepare(view(),scope(),format!("mock-{p}"),p.into(),serde_json::from_value(target.clone()).unwrap());
            let apply=|d:Value| repo_issue_tracker_apply(view(),scope(),format!("mock-{p}"),p.into(),serde_json::from_value(d).unwrap());
            let draft=|e:&Editor| json!({"target":target,"ticket":e.ticket,"revision":e.revision,"title":e.title,"description":e.description,"priority":e.priority,"transitionId":move_id});
            let snapshot=prepare().await.unwrap();
            let options=&snapshot.workflow.as_ref().unwrap().options;
            assert_eq!(options.len(), if p=="linear"{2}else{1});
            assert_eq!(options[0].id,move_id);
            let mut bad=draft(&snapshot);
            bad["transitionId"]=json!(invalid);
            assert_eq!(apply(bad).await.unwrap_err(),INVALID);
            if p=="jira" {
                let mut mixed=draft(&prepare().await.unwrap());
                mixed["title"]=json!("No second write");
                assert_eq!(apply(mixed).await.unwrap_err(),INVALID);
            }
            let stale=draft(&prepare().await.unwrap());
            MOCK.with(|m|m.borrow_mut().workflow_changed=true);
            assert_eq!(apply(stale).await.unwrap_err(),STALE);
            MOCK.with(|m|{
                assert!(m.borrow().writes.is_empty());
                m.borrow_mut().workflow_changed=false;
                m.borrow_mut().wrong_state=true;
            });
            let lost=draft(&prepare().await.unwrap());
            assert_eq!(apply(lost.clone()).await.unwrap_err(),UNKNOWN);
            assert_eq!(apply(lost).await.unwrap_err(),STALE);
            MOCK.with(|m|m.borrow_mut().wrong_state=false);
            let valid=draft(&prepare().await.unwrap());
            assert_eq!(apply(valid).await.unwrap(),key);
            MOCK.with(|m|{
                let host=m.borrow();
                assert_eq!(host.writes.len(),2);
                if p=="linear" {assert_eq!(host.writes[1],json!({"stateId":"doing"}));}
            });
        }).await;
    }
    forget_current(label);
}
