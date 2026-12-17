//! Fixtures adapted from T3 GitHubIssueTracker.test.ts. MIT © 2026 T3 Tools Inc.
use super::*;
use crate::browser::app_windows;
use std::cell::RefCell;

fn blob(name: &str, raw: &str) -> Value {
    json!({"name":name,"object":{"__typename":"Blob","isTruncated":false,"text":raw}})
}
fn data() -> Value {
    json!({"data":{"viewer":{"login":"person","id":"u1"},"repository":{
        "nameWithOwner":"Acme/App","id":"r1",
        "issueTemplates":[null,{"filename":" ","name":"skip"},{"filename":".github/ISSUE_TEMPLATE/bug.yml","name":"Legacy"}, {"filename":"feature.md","name":"Feature",
            "labels":{"nodes":[{"name":"help, wanted"},null]},"assignees":{"nodes":[{"login":"tester"}]},"body":"Example."}],
        "templateDirectory":{"__typename":"Tree","entries":[
            blob("config.yml","blank_issues_enabled: false # use a template"),
            blob("bug.yml",r#"name: Bug report
description: Report broken behavior.
title: "[Bug]: "
labels: [bug, needs-triage]
assignees: "octocat, theo"
body:
  - type: markdown
    attributes:
      value: Search existing issues first.
  - type: checkboxes
    attributes:
      label: Before submitting
      options:
        - label: I searched existing issues.
          required: true
  - type: dropdown
    attributes:
      label: Area
      description: Which part is affected?
      options: [Web, Server]
      default: 1
    validations:
      required: true
  - type: textarea
    attributes:
      label: Steps to reproduce
      placeholder: Start the app.
  - type: input
    attributes:
      label: Version
      value: main
  - type: upload
    attributes:
      label: Supporting files
      description: Redact secrets before uploading."#),
            blob("invalid.yml","name: No description\nbody: []"),
            blob("blank.yml","name: ' '\ndescription: blank\nbody: []"),
            blob("alias.yml","name: Recurse\ndescription: test\nbody: &a [*a]"),
            {"name":"ignored.png","object":null}
        ]}
    }}})
}
fn draft(page: &Page) -> Draft {
    Draft {
        revision: page.revision.clone(),
        template_key: Some("bug.yml".into()),
        title: "- Important".into(),
        body: "--input @draft".into(),
        labels: vec!["help, wanted".into()],
        assignees: vec!["tester".into()],
    }
}
const REPO: &str = "acme/app";

#[test]
fn merges_markdown_and_yaml_like_t3_without_offering_a_forbidden_blank() {
    let page = parse(&data().to_string(), REPO).unwrap();
    assert!(!page.blank_issues_enabled);
    assert_eq!(page.templates.len(), 2);
    let form = &page.templates[0];
    assert_eq!(form.name, "Bug report");
    assert_eq!(form.title, "[Bug]: ");
    assert_eq!(form.labels, ["bug", "needs-triage"]);
    assert_eq!(form.assignees, ["octocat", "theo"]);
    assert_eq!(form.body,"Search existing issues first.\n\n### Before submitting\n\n- [ ] I searched existing issues. (required)\n\n### Area\n\nWhich part is affected?\n\nRequired.\n\nChoose one:\n\n- Web\n- Server (default)\n\n### Steps to reproduce\n\nExample:\n> Start the app.\n\n### Version\n\nmain\n\n### Supporting files\n\nRedact secrets before uploading.");
    let md = &page.templates[1];
    assert_eq!(md.labels, ["help, wanted"]);
    assert_eq!(md.assignees, ["tester"]);
    assert_eq!(md.body, "Example.");
}

#[test]
fn keeps_typed_choices_defaults_and_guidance_from_forms() {
    let mut list = vec![];
    let dir = json!({"__typename":"Tree","entries":[blob("opts.YAML",r#"name: Choices
title:
description: Test
labels: [42, true]
body:
 - type: dropdown
   id: Options
   attributes:
     options: [false, 2, "three"]
     multiple: true
     default: [0, 2]
 - type: textarea
   attributes:
     label: Output
     placeholder: |-
       first
       next
     render: yaml
   validations:
     accept: .txt"#)]});
    assert!(forms::append(&dir, &mut list).unwrap());
    assert_eq!(list[0].labels, ["42", "true"]);
    assert!(list[0].title.is_empty());
    assert_eq!(list[0].body,"### Options\n\nChoose one or more:\n\n- false (default)\n- 2\n- three (default)\n\n### Output\n\nExample:\n> first\n> next\n\nFormat: yaml\n\nAccepted files: .txt");
}

#[test]
fn truncated_or_invalid_configuration_and_wrong_repository_do_not_enable_blanks() {
    let mut value = data();
    assert!(parse(&value.to_string(), "acme/other").is_err());
    value["errors"] = json!([{"message":"unsafe"}]);
    assert!(parse(&value.to_string(), REPO).is_err());
    for invalid in [
        json!({"name":"config.yml","object":{"__typename":"Blob","isTruncated":true,"text":"ok"}}),
        blob("config.yml", "blank_issues_enabled: invalid"),
        blob("config.yml", "broken: ["),
    ] {
        let mut value = data();
        value["data"]["repository"]["templateDirectory"]["entries"][0] = invalid;
        assert!(parse(&value.to_string(), REPO).is_err());
    }
}

#[test]
fn rejects_stale_policy_identity_missing_template_and_invalid_draft_before_post() {
    let page = parse(&data().to_string(), REPO).unwrap();
    let mut d = draft(&page);
    let mut other = data();
    other["data"]["viewer"]["id"] = json!("u2");
    assert!(d
        .request(&parse(&other.to_string(), REPO).unwrap())
        .is_err());
    other["data"]["viewer"]["id"] = json!("u1");
    other["data"]["repository"]["templateDirectory"] = Value::Null;
    let blank = parse(&other.to_string(), REPO).unwrap();
    assert!(d.request(&blank).is_err());
    d.template_key = Some("missing".into());
    assert!(d.request(&page).is_err());
    d.template_key = None;
    assert!(d.request(&page).is_err());
    d.revision = blank.revision.clone();
    assert!(d.request(&blank).is_ok());
    d.assignees = vec!["--admin".into()];
    assert_eq!(d.request(&blank).unwrap_err(), INVALID);
}

tokio::task_local! {
    static CALLS: RefCell<Vec<String>>;
}
pub(super) async fn cli_with_input(
    program: &str,
    args: &[&str],
    cwd: &std::path::Path,
    input: Option<Vec<u8>>,
) -> Result<String, &'static str> {
    assert_eq!(program, "gh");
    assert_eq!(cwd, neutral_dir().unwrap());
    assert_eq!(&args[..3], ["api", "--hostname", "github.com"]);
    let body: Value = serde_json::from_slice(&input.unwrap()).unwrap();
    CALLS.with(|c| c.borrow_mut().push(args[3].into()));
    match &args[3..] {
        ["graphql", "--input", "-"] => {
            assert_eq!(body["variables"], json!({"owner":"acme","name":"app"}));
            assert_eq!(body["query"], QUERY);
            Ok(data().to_string())
        }
        ["-X", "POST", "repos/acme/app/issues", "--input", "-"] => {
            assert_eq!(
                body,
                json!({"title":"- Important","body":"--input @draft","labels":["help, wanted"],"assignees":["tester"]})
            );
            Ok(json!({"number":9,"html_url":"https://github.com/acme/app/issues/9","user":{"login":"person"},"labels":[],"assignees":[]}).to_string())
        }
        _ => panic!("unexpected provider command"),
    }
}

#[tokio::test]
async fn checks_person_window_space_checkout_and_origin_for_read_and_explicit_submit() {
    use crate::{agents::run_control::windows::note_window, app::runtime::MistyRuntime};
    use tauri::Manager;
    let _serial = app_windows::TEST_WINDOWS.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(
        dir.path().to_path_buf(),
    )));
    let label = "window-49184";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let window = || app.get_webview(label).unwrap();
    let root = dir.path().join("repo");
    let repo = git2::Repository::init(&root).unwrap();
    repo.remote("origin", "https://github.com/acme/app.git")
        .unwrap();
    let folder = root.canonicalize().unwrap().to_string_lossy().into_owned();
    let make = || Target {
        account: "owner".into(),
        profile: "p1".into(),
        space_id: Some("team".into()),
        window_id: "w1".into(),
        remote: "https://github.com/acme/app".into(),
        folder: folder.clone(),
    };
    app_windows::set_current(
        label,
        app_windows::WindowState {
            profile: "p1".into(),
            window_id: "w1".into(),
            space: Some("team".into()),
        },
    );
    CALLS
        .scope(Default::default(), async {
            note_window(label, "owner");
            assert!(repo_github_issue_templates(window(), make()).await.is_err());
            crate::engines::store::add_project(
                &app.state::<MistyRuntime>().environment.store(),
                "owner",
                &folder,
            )
            .unwrap();
            for mut target in [make(), make(), make(), make()].into_iter().enumerate() {
                match target.0 {
                    0 => target.1.profile = "other".into(),
                    1 => target.1.window_id = "other".into(),
                    2 => target.1.account = "other".into(),
                    _ => target.1.space_id = None,
                }
                assert!(repo_github_issue_templates(window(), target.1)
                    .await
                    .is_err());
            }
            assert!(CALLS.with(|c| c.borrow().is_empty()));
            let page = repo_github_issue_templates(window(), make()).await.unwrap();
            assert_eq!(CALLS.with(|c| c.borrow().clone()), ["graphql"]);
            let result = repo_github_create_issue(window(), make(), draft(&page))
                .await
                .unwrap();
            assert!(!result.metadata_applied);
            repo.remote_set_url("origin", "https://github.com/other/app")
                .unwrap();
            assert!(repo_github_create_issue(window(), make(), draft(&page))
                .await
                .is_err());
            assert_eq!(
                CALLS.with(|c| c.borrow().clone()),
                ["graphql", "graphql", "-X"]
            );
        })
        .await;
    app_windows::forget_current(label);
    note_window(label, "");
}
