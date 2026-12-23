use super::*;
use serde_json::json;

fn person(id: u64) -> Person {
    Person {
        id,
        login: format!("member-{id}"),
    }
}

fn target(gitlab: bool) -> Target {
    Target {
        account: "account".into(),
        folder: "repo".into(),
        remote: "origin".into(),
        number: 7,
        head_sha: "a".repeat(40),
        url: if gitlab {
            "https://gitlab.com/org/group/repo/-/merge_requests/7"
        } else {
            "https://github.com/org/repo/pull/7"
        }
        .into(),
    }
}

#[test]
fn github_only_changes_one_validated_person() {
    let api = Provider::new("github.com/org/repo", 7).unwrap();
    assert_eq!(
        api.candidate_path(2),
        "repos/org/repo/assignees?per_page=50&page=2"
    );
    let t = target(false);
    let raw = json!({"number":7,"html_url":t.url,"head":{"sha":t.head_sha},"state":"open","user":{"id":1},"requested_reviewers":[person(3)],"requested_teams":[]});
    let list = api.snapshot(&raw, &t).unwrap().list(
        Some(person(2)),
        vec![person(1), person(3), person(4)],
        1,
    );
    assert_eq!(list.candidates, [person(4)]);
    let change = |action, p| api.change(action, &person(p), &[person(3)], &person(2), &list);
    let path = "repos/org/repo/pulls/7/requested_reviewers";
    assert_eq!(
        change(Action::Request, 4).unwrap(),
        ("POST", path.into(), "reviewers[]=member-4".into())
    );
    assert_eq!(
        change(Action::Remove, 3).unwrap(),
        ("DELETE", path.into(), "reviewers[]=member-3".into())
    );
    for id in [1, 3, 5, 6] {
        assert!(change(Action::Request, id).is_err());
    }
    assert!(change(Action::Remove, 4).is_err());
    assert!(api
        .change(Action::Request, &person(4), &[], &person(2), &list)
        .is_err());
    assert!(api
        .change(Action::Request, &person(4), &[person(3)], &person(8), &list)
        .is_err());
    assert!(api
        .change(
            Action::Request,
            &Person {
                id: 4,
                login: "--repo=other".into()
            },
            &[person(3)],
            &person(2),
            &list
        )
        .is_err());
    for (key, bad) in [
        ("head", json!({"sha":"b".repeat(40)})),
        ("html_url", json!("https://github.com/org/other/pull/7")),
        ("number", json!(8)),
        ("state", json!("closed")),
        ("requested_reviewers", json!(null)),
        ("requested_reviewers", json!([person(1), person(1)])),
    ] {
        let mut changed = raw.clone();
        changed[key] = bad;
        assert!(api.snapshot(&changed, &t).is_err(), "{key}");
    }
}

#[test]
fn gitlab_replacement_preserves_other_ids_including_off_page_members() {
    let api = Provider::new("gitlab.com/org/group/repo", 7).unwrap();
    assert_eq!(
        api.candidate_path(1),
        "projects/org%2Fgroup%2Frepo/members/all?per_page=50&page=1"
    );
    let t = target(true);
    let mut raw = json!({"iid":7,"web_url":t.url,"diff_refs":{"head_sha":t.head_sha},"state":"opened","author":{"id":1},"reviewers":[{"id":9,"username":"member-9"},{"id":3,"username":"member-3"}]});
    let list = api
        .snapshot(&raw, &t)
        .unwrap()
        .list(Some(person(2)), vec![person(4)], 2);
    let change = |action, p| {
        api.change(
            action,
            &person(p),
            &[person(3), person(9)],
            &person(2),
            &list,
        )
    };
    let path = "projects/org%2Fgroup%2Frepo/merge_requests/7";
    assert_eq!(
        change(Action::Request, 4).unwrap(),
        ("PUT", path.into(), "reviewer_ids=3,9,4".into())
    );
    assert_eq!(
        change(Action::Remove, 3).unwrap(),
        ("PUT", path.into(), "reviewer_ids=9".into())
    );
    assert!(api
        .change(Action::Remove, &person(3), &[person(3)], &person(2), &list)
        .is_err());
    raw["reviewers"] = json!([{"id":9,"username":"member-9"}]);
    let last = api
        .snapshot(&raw, &t)
        .unwrap()
        .list(Some(person(2)), vec![], 1);
    assert_eq!(
        api.change(Action::Remove, &person(9), &[person(9)], &person(2), &last)
            .unwrap()
            .2,
        "reviewer_ids="
    );
    raw["reviewers"] = json!([{"id":9,"username":"member-9"},{"username":"unknown"}]);
    assert!(api.snapshot(&raw, &t).is_err());
}

#[test]
fn pages_are_bounded_and_fetched_before_filtering() {
    for page in [0, MAX_PAGE + 1] {
        assert!(valid_page(page).is_err());
    }
    let snapshot = || Snapshot {
        author: 1,
        requested: vec![person(2)],
    };
    let full = || (1..=PER_PAGE as u64).map(person).collect();
    let list = snapshot().list(None, full(), 1);
    assert_eq!(list.candidates.len(), PER_PAGE - 2);
    assert!(list.has_more);
    assert!(!snapshot().list(Some(person(3)), full(), MAX_PAGE).has_more);
    let api = Provider::new("github.com/org/repo", 7).unwrap();
    assert!(api
        .change(Action::Remove, &person(2), &[person(2)], &person(3), &list)
        .is_err());
    for p in [
        json!({"id":0,"login":"member"}),
        json!({"id":2,"login":"-opts"}),
        json!({"id":2,"login":"a,b"}),
        json!({"id":2,"login":"A/B"}),
    ] {
        assert!(api.person(&p).is_err());
    }
}

// Route the complete native command through a task-local fixture. No global
// PATH, provider credentials or real network requests, even in parallel tests.
tokio::task_local! {
    static CALLS: std::cell::RefCell<Vec<Vec<String>>>;
}

pub(super) async fn cli(program: &str, args: &[&str], cwd: &Path) -> Result<String, &'static str> {
    assert_eq!(cwd, neutral_dir().unwrap());
    assert_eq!(args[0], "api");
    assert_eq!(args[1], "--hostname");
    let lab = program == "glab";
    assert_eq!(program, if lab { "glab" } else { "gh" });
    assert_eq!(args[2], if lab { "gitlab.com" } else { "github.com" });
    CALLS.with(|c| {
        c.borrow_mut()
            .push(args.iter().map(|s| s.to_string()).collect())
    });
    let t = target(lab);
    let p = |n| {
        if lab {
            json!({"id":n,"username":person(n).login})
        } else {
            json!(person(n))
        }
    };
    let data = match args[3] {
        "user" => p(8),
        "repos/org/repo/teams?per_page=50&page=1" => return Err("no team access"),
        "projects/org%2Fgroup%2Frepo/members/all?per_page=50&page=1"
        | "repos/org/repo/assignees?per_page=50&page=1" => json!([p(1), p(3), p(4)]),
        "projects/org%2Fgroup%2Frepo/merge_requests/7" => {
            json!({"iid":7,"web_url":t.url,"sha":t.head_sha,"state":"opened","author":p(1),"reviewers":[p(3)]})
        }
        "repos/org/repo/pulls/7" => {
            json!({"number":7,"html_url":t.url,"head":{"sha":t.head_sha},"state":"open","user":p(1),"requested_reviewers":[p(3)],"requested_teams":[]})
        }
        "-X" => return Err("lost response"),
        other => panic!("unexpected fixture request {other}"),
    };
    Ok(data.to_string())
}

#[tokio::test]
async fn both_forges_verify_ownership_on_read_and_before_one_non_replayed_write() {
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
    let label = "window-49171";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let window = || app.get_webview(label).unwrap();
    let store = app.state::<MistyRuntime>().environment.store();
    for lab in [false, true] {
        let remote = if lab {
            "https://gitlab.com/org/group/repo.git"
        } else {
            "https://github.com/org/repo.git"
        };
        let root = dir.path().join(if lab { "lab" } else { "hub" });
        let repo = git2::Repository::init(&root).unwrap();
        repo.remote("origin", remote).unwrap();
        let folder = root.canonicalize().unwrap().to_string_lossy().into_owned();
        crate::engines::store::add_project(&store, "account", &folder).unwrap();
        let t = || Target {
            folder: folder.clone(),
            remote: remote.into(),
            ..target(lab)
        };
        CALLS
            .scope(Default::default(), async {
                note_window(label, "other");
                assert!(repo_pr_reviewers(window(), t(), 1).await.is_err());
                note_window(label, "account");
                assert!(repo_pr_reviewers(window(), t(), 0).await.is_err());
                assert!(CALLS.with(|c| c.borrow().is_empty()));
                let page = repo_pr_reviewers(window(), t(), 1).await.unwrap();
                assert_eq!(page.candidates, [person(4)]);
                assert_eq!(page.requested, [person(3)]);
                assert_eq!(page.teams_available, (!lab).then_some(false));
                let change = |expected| {
                    repo_pr_change_reviewer(
                        window(),
                        t(),
                        1,
                        page.viewer.clone().unwrap(),
                        expected,
                        person(4),
                        Action::Request,
                    )
                };
                assert_eq!(change(vec![]).await.unwrap_err(), CHANGED);
                assert_eq!(
                    change(page.requested.clone()).await.unwrap_err(),
                    UNCONFIRMED
                );
                let count = CALLS.with(|c| c.borrow().len());
                repo.remote_set_url("origin", "https://github.com/org/replaced.git")
                    .unwrap();
                assert!(change(page.requested.clone()).await.is_err());
                CALLS.with(|calls| {
                    let all = calls.borrow();
                    assert_eq!(all.len(), count);
                    let writes = all.iter().filter(|a| a[3] == "-X").collect::<Vec<_>>();
                    assert_eq!(writes.len(), 1);
                    let expected = if lab {
                        [
                            "PUT",
                            "projects/org%2Fgroup%2Frepo/merge_requests/7",
                            "-f",
                            "reviewer_ids=3,4",
                        ]
                    } else {
                        [
                            "POST",
                            "repos/org/repo/pulls/7/requested_reviewers",
                            "-f",
                            "reviewers[]=member-4",
                        ]
                    };
                    assert_eq!(&writes[0][4..], &expected);
                });
            })
            .await;
    }
}

#[test]
fn team_and_user_ids_are_independent_and_both_rechecked() {
    let api = Provider::new("github.com/org/repo", 7).unwrap();
    let target = target(false);
    let input = json!({"number":7,"html_url":target.url,"head":{"sha":target.head_sha},"state":"open",
        "user":{"id":1},"requested_reviewers":[person(3)],"requested_teams":[{"id":3,"slug":"design"}]});
    let snapshot = || api.snapshot(&input, &target).unwrap();
    let mut list = snapshot().list(Some(person(2)), vec![person(4)], 1);
    let roster = api
        .teams(&json!([{"id":3,"slug":"design"},{"id":1,"slug":"build"},{"id":4,"slug":"ops"}]))
        .unwrap();
    list.add_teams(1, Ok(roster.clone()));
    assert_eq!(list.teams_available, Some(true));
    assert_eq!(list.requested, [person(3), roster[0].clone()]);
    assert_eq!(
        list.candidates,
        [person(4), roster[1].clone(), roster[2].clone()]
    );
    let change = |a, p: &Person| api.change(a, p, &list.requested, &person(2), &list);
    let path = "repos/org/repo/pulls/7/requested_reviewers";
    assert_eq!(
        change(Action::Request, &roster[2]).unwrap(),
        ("POST", path.into(), "team_reviewers[]=ops".into())
    );
    assert_eq!(
        change(Action::Remove, &roster[0]).unwrap(),
        ("DELETE", path.into(), "team_reviewers[]=design".into())
    );
    assert_eq!(
        change(Action::Remove, &person(3)).unwrap().2,
        "reviewers[]=member-3"
    );
    assert!(api
        .change(Action::Request, &roster[1], &[person(3)], &person(2), &list)
        .is_err());
    let absent = Person {
        id: 4,
        login: "other/ops".into(),
    };
    assert!(change(Action::Request, &absent).is_err());
    let mut no_access = snapshot().list(Some(person(2)), vec![person(4)], 1);
    no_access.add_teams(1, Err("no access"));
    assert!(api
        .change(
            Action::Request,
            &roster[2],
            &list.requested,
            &person(2),
            &no_access
        )
        .is_err());
    assert!(api
        .change(
            Action::Remove,
            &roster[0],
            &list.requested,
            &person(2),
            &no_access
        )
        .is_ok());
}

#[test]
fn team_pages_reject_ambiguous_or_cross_repository_identities() {
    let api = Provider::new("github.com/org/repo", 7).unwrap();
    for value in [
        json!([{"id":1,"slug":"dev","organization":{"login":"other"}}]),
        json!([{"id":1,"slug":"dev"},{"id":2,"slug":"DEV"}]),
        json!([{"id":1,"slug":"dev"},{"id":1,"slug":"staff"}]),
        json!([{"id":1,"slug":"-option"}]),
        json!([{"id":1,"slug":"a/b"}]),
        json!([{"id":1,"slug":"a,b"}]),
        json!([{"id":1}]),
        json!(null),
    ] {
        assert!(api.teams(&value).is_err());
    }
    assert!(Provider::new("gitlab.com/org/repo", 7)
        .unwrap()
        .teams(&json!([{"id":1,"slug":"ops"}]))
        .is_err());
    let mut list = Snapshot {
        author: 1,
        requested: vec![],
    }
    .list(None, vec![], 1);
    list.add_teams(
        1,
        Ok((1..=PER_PAGE)
            .map(|i| Person {
                id: i as u64,
                login: format!("org/team-{i}"),
            })
            .collect()),
    );
    assert!(list.has_more);
}
