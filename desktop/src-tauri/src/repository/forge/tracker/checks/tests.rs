use super::*;
use serde_json::json;

fn target() -> CheckTarget {
    CheckTarget {
        account: "a".into(),
        folder: "/allowed".into(),
        remote: "https://github.com/A/B".into(),
        number: 3,
        url: "https://github.com/A/B/pull/3".into(),
        head_sha: "a".repeat(40),
        name: "Build".into(),
        check_url: "https://github.com/A/B/actions/runs/45/job/12".into(),
    }
}
fn pr(t: &CheckTarget) -> ForgePullRequest {
    crate::repository::forge::parse_prs(
        vec![json!({
           "number":t.number,"url":t.url,"headRefOid":t.head_sha,
           "statusCheckRollup":[{"name":t.name,"detailsUrl":t.check_url,"conclusion":"FAILURE"}]
        })],
        "github",
    )
    .pop()
    .unwrap()
}
#[test]
fn verifies_current_revision_check_and_provider_path() {
    let mut t = target();
    let original = pr(&t);
    let ci = source("github.com/a/b", &t, &original).unwrap();
    assert_eq!(ci.job_path(12, false), "repos/a/b/actions/jobs/12/logs");
    assert_eq!(ci.job_path(12, true), "repos/a/b/actions/jobs/12/rerun");
    t.head_sha = "b".repeat(40);
    assert!(source("github.com/a/b", &t, &original).is_err());
    t = target();
    for url in [
        "https://github.com/a/other/actions/runs/45/job/12",
        "https://github.com/a/b/actions/runs/45/job/../12",
        "https://github.com/a/b/actions/runs/45/job/12?token=a",
        "https://example.org/a/b/actions/runs/45/job/12",
        "https://github.com/a/b/actions/runs/0/job/15",
    ] {
        t.check_url = url.into();
        assert!(source("github.com/a/b", &t, &pr(&t)).is_err());
    }
}
#[test]
fn matches_job_and_rechecks_status_and_signed_in_viewer() {
    let t = target();
    let ci = source("github.com/a/b", &t, &pr(&t)).unwrap();
    let mut doc = json!({"jobs":[{"id":12,"run_id":45,"name":"tests","head_sha":t.head_sha,
   "conclusion":"failure","steps":[{"name":"Lint","conclusion":"failure"},{"name":"Post","conclusion":"success"}]}]});
    let (jobs, _) = ci.parse_jobs(&doc, &t.head_sha).unwrap();
    assert_eq!(jobs[0].failed_steps, vec!["Lint"]);
    let viewer = Viewer {
        id: 1,
        login: "owner".into(),
    };
    assert!(verify_retry(&jobs, &jobs[0], &viewer, Some(&viewer)).is_ok());
    assert!(verify_retry(&jobs, &jobs[0], &viewer, None).is_err());
    assert!(verify_retry(
        &jobs,
        &jobs[0],
        &viewer,
        Some(&Viewer {
            id: 2,
            login: "other".into()
        })
    )
    .is_err());
    doc["jobs"][0]["conclusion"] = json!("success");
    let (now, _) = ci.parse_jobs(&doc, &t.head_sha).unwrap();
    assert!(verify_retry(&now, &jobs[0], &viewer, Some(&viewer)).is_err());
    assert!(verify_retry(&now, &now[0], &viewer, Some(&viewer)).is_err());
    assert!(ci.parse_jobs(&doc, &"b".repeat(40)).is_err());
    doc["jobs"][0]["run_id"] = json!(50);
    assert!(ci.parse_jobs(&doc, &t.head_sha).is_err());
    doc["jobs"][0]["id"] = json!(13);
    assert!(ci.parse_jobs(&doc, &t.head_sha).is_err());
}
#[test]
fn gitlab_is_bound_to_the_exact_pipeline_and_mr_head() {
    let mut t = target();
    t.name = "GitLab pipeline".into();
    t.url = "https://gitlab.com/org/team/repo/-/merge_requests/3".into();
    t.check_url = "https://gitlab.com/org/team/repo/-/pipelines/11".into();
    let pr = crate::repository::forge::parse_prs(
        vec![json!({"iid":3,"web_url":t.url,"sha":t.head_sha,
    "head_pipeline":{"web_url":t.check_url,"status":"failed"}})],
        "gitlab",
    )
    .pop()
    .unwrap();
    let ci = source("gitlab.com/org/team/repo", &t, &pr).unwrap();
    assert_eq!(
        ci.job_path(45, false),
        "projects/org%2Fteam%2Frepo/jobs/45/trace"
    );
    assert_eq!(
        ci.job_path(45, true),
        "projects/org%2Fteam%2Frepo/jobs/45/retry"
    );
    let mut raw =
        json!([{"id":45,"name":"build","status":"failed","pipeline":{"id":11,"sha":t.head_sha}}]);
    assert!(ci.parse_jobs(&raw, &t.head_sha).is_ok());
    raw[0]["pipeline"]["id"] = json!(12);
    assert!(ci.parse_jobs(&raw, &t.head_sha).is_err());
}
#[test]
fn log_tail_keeps_earlier_errors_and_bounded_unicode_without_terminal_controls() {
    let log = format!(
        "header\r\n\x1b[31m##[error] compile failed\x1b[0m\nTOKEN=secret-value\n{}\u{202e}end",
        ("🦀".repeat(60) + "\n").repeat(200)
    );
    let out = logs::excerpt(&log).unwrap();
    assert!(out.truncated && out.text.len() <= 16384);
    assert!(out.text.contains("compile failed") && out.text.contains("… earlier errors …"));
    assert!(out.text.ends_with("end"));
    assert!(
        !out.text.contains("secret-value")
            && !out.text.contains('\x1b')
            && !out.text.contains('\u{202e}')
    );
    assert!(logs::excerpt("\n\n\n").is_none());
}
