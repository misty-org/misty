use crate::server_api::fake_server::{self, Reply};

use super::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-artifact-tools-")
        .tempdir()
        .unwrap()
}

fn place(folder: Option<PathBuf>) -> Place {
    Place {
        space: "sp".into(),
        agent: "scout".into(),
        thread: "th".into(),
        account: "ada".into(),
        folder,
    }
}

#[test]
fn only_files_inside_the_run_s_folder_are_saved() {
    let root = scratch();
    let folder = root.path().join("run");
    std::fs::create_dir_all(folder.join("out")).unwrap();
    std::fs::write(folder.join("out/chart.png"), b"png").unwrap();
    std::fs::write(root.path().join("secret.txt"), b"no").unwrap();

    let found = inside(&folder, " out/chart.png ").unwrap();
    assert_eq!(relative(&folder, &found), "out/chart.png");
    let absolute = folder.join("out/chart.png").display().to_string();
    assert_eq!(inside(&folder, &absolute).unwrap(), found);

    assert_eq!(
        inside(&folder, "../secret.txt").unwrap_err(),
        "Give a path inside your folder."
    );
    let outside = root.path().join("secret.txt").display().to_string();
    assert_eq!(
        inside(&folder, &outside).unwrap_err(),
        "Only files in your own folder can be saved as artifacts."
    );
    assert!(inside(&folder, "out")
        .unwrap_err()
        .ends_with("isn't a file."));
    assert!(inside(&folder, "out/missing.png")
        .unwrap_err()
        .starts_with("There's no file at"));
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_folder_is_refused() {
    let root = scratch();
    let folder = root.path().join("run");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(root.path().join("secret.txt"), b"no").unwrap();
    std::os::unix::fs::symlink(root.path().join("secret.txt"), folder.join("link.txt")).unwrap();
    assert_eq!(
        inside(&folder, "link.txt").unwrap_err(),
        "Only files in your own folder can be saved as artifacts."
    );
}

#[test]
fn names_are_made_safe_to_land_in_a_folder() {
    assert_eq!(safe_name("Report: final/v2.pdf"), "Report  final v2.pdf");
    assert_eq!(safe_name("..hidden"), "hidden");
    assert_eq!(safe_name(" \n "), "artifact");
    assert_eq!(safe_name(&"x".repeat(300)).chars().count(), 200);
}

#[test]
fn a_server_refusal_keeps_its_code_or_says_it_failed() {
    let coded = crate::server_api::ServerError {
        status: 413,
        code: "storage_limit".into(),
        message: "full".into(),
    };
    assert_eq!(
        server_refused(coded),
        ("storage_limit".to_owned(), "full".to_owned())
    );
    let bare = crate::server_api::ServerError {
        status: 500,
        code: String::new(),
        message: "broke".into(),
    };
    assert_eq!(server_refused(bare).0, "artifacts_failed");
}

#[test]
fn a_run_in_no_space_is_offered_no_artifact_tools() {
    assert!(instructions("no-such-run").is_none());
    assert!(internal_name("no-such-run", ARTIFACTS_SAVE).is_none());
    assert!(offered("no-such-run").is_empty());
    assert_eq!(
        space_of(&json!({ "engine": { "space": "" }, "agent_memory": { "space_id": "sp" } })),
        Some("sp".into())
    );
    assert_eq!(space_of(&json!({})), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_fetches_the_asked_version_into_the_artifacts_folder() {
    let fake = fake_server::start(|seen, _| match seen.decoded_path().as_str() {
        "/v1/spaces/sp/artifacts/art_1" => Reply::json(
            200,
            json!({ "id": "art_1", "name": "../Q3: plan.md", "current_version": 4, "version_count": 4 }),
        ),
        "/v1/spaces/sp/artifacts/art_1/content?version=2" => Reply::bytes(200, b"second"),
        "/v1/spaces/sp/artifacts/art_1/content" => Reply::bytes(200, b"fourth"),
        _ => Reply::json(404, json!({ "error": "not_found" })),
    })
    .await;
    let server = fake.signed_in("ada");
    let root = scratch();
    let run = place(Some(root.path().to_path_buf()));

    let read_back = read(&server, &run, &json!({ "id": "art_1", "version": 2 }))
        .await
        .unwrap();
    let landed = root.path().join("artifacts/Q3  plan.md");
    assert_eq!(read_back["path"], landed.display().to_string());
    assert_eq!(read_back["version"], 2);
    assert_eq!(read_back["artifact"]["versions"], 4);
    assert_eq!(std::fs::read(&landed).unwrap(), b"second");

    let newest = read(&server, &run, &json!({ "id": "art_1", "version": 0 }))
        .await
        .unwrap();
    assert_eq!(newest["version"], 4);
    assert_eq!(std::fs::read(&landed).unwrap(), b"fourth");

    assert_eq!(
        read(&server, &run, &json!({ "id": " " }))
            .await
            .unwrap_err()
            .0,
        "bad_input"
    );
    assert_eq!(
        read(&server, &place(None), &json!({ "id": "art_1" }))
            .await
            .unwrap_err()
            .0,
        "no_folder"
    );
    assert_eq!(
        read(&server, &run, &json!({ "id": "art_9" }))
            .await
            .unwrap_err()
            .0,
        "not_found"
    );
}

fn made(id: &str, version: u64, thread: &str, path: &str) -> Value {
    json!({
        "id": id,
        "space_id": "sp",
        "name": "chart.png",
        "current_version": version,
        "version_count": version,
        "agent_id": "scout",
        "thread_id": thread,
        "path": path,
    })
}

async fn space(listed: Value) -> fake_server::Fake {
    fake_server::start(move |seen, _| {
        let path = seen.decoded_path();
        match (seen.method.as_str(), path.as_str()) {
            ("GET", listing) if listing.starts_with("/v1/spaces/sp/artifacts?") => {
                Reply::json(200, json!({ "artifacts": listed, "next_cursor": "" }))
            }
            ("POST", "/v1/spaces/sp/artifacts/uploads") => {
                Reply::json(200, json!({ "upload_id": "up_1", "present": true }))
            }
            ("POST", "/v1/spaces/sp/artifacts/art_1/versions") => {
                Reply::json(200, made("art_1", 3, "th", "out/chart.png"))
            }
            ("POST", "/v1/spaces/sp/artifacts") => {
                let body = seen.json();
                Reply::json(
                    200,
                    made(
                        "art_new",
                        1,
                        body["thread_id"].as_str().unwrap_or(""),
                        body["path"].as_str().unwrap_or(""),
                    ),
                )
            }
            _ => Reply::json(404, json!({ "error": "not_found" })),
        }
    })
    .await
}

fn run_folder() -> tempfile::TempDir {
    let root = scratch();
    std::fs::create_dir_all(root.path().join("out")).unwrap();
    std::fs::write(root.path().join("out/chart.png"), b"png").unwrap();
    root
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_the_thread_s_own_file_again_makes_a_new_version() {
    let fake = space(json!([
        made("art_other", 5, "elsewhere", "out/chart.png"),
        made("art_1", 2, "th", "out/chart.png"),
    ]))
    .await;
    let server = fake.signed_in("ada");
    let root = run_folder();
    let run = place(Some(root.path().to_path_buf()));
    let asked_project = std::sync::atomic::AtomicBool::new(false);

    let (artifact, before) = save(
        &server,
        &run,
        &json!({ "path": "out/chart.png" }),
        || async {
            asked_project.store(true, std::sync::atomic::Ordering::SeqCst);
            "proj".to_owned()
        },
    )
    .await
    .unwrap();
    assert_eq!((artifact.id.as_str(), before), ("art_1", 2));
    assert!(!asked_project.load(std::sync::atomic::Ordering::SeqCst));
    let answer = saved(&artifact, before);
    assert_eq!(answer["new_version"], true);
    assert_eq!(answer["artifact"]["version"], 3);

    let seen = fake.seen();
    assert!(seen[0].decoded_path().contains("thread_id=th"));
    let version = seen
        .iter()
        .find(|one| one.path.ends_with("/versions"))
        .unwrap();
    assert_eq!(
        version.json(),
        json!({ "upload_id": "up_1", "agent_id": "scout", "thread_id": "th" })
    );
    assert!(!seen
        .iter()
        .any(|one| one.method == "POST" && one.decoded_path() == "/v1/spaces/sp/artifacts"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_new_to_this_thread_becomes_an_artifact_tagged_with_its_project() {
    let fake = space(json!([
        made("art_other", 5, "elsewhere", "out/chart.png"),
        made("art_1", 2, "th", "out/older.png"),
    ]))
    .await;
    let server = fake.signed_in("ada");
    let root = run_folder();
    let run = place(Some(root.path().to_path_buf()));

    let (artifact, before) = save(
        &server,
        &run,
        &json!({ "path": "out/chart.png", "name": "Q3: chart.png" }),
        || async { "proj".to_owned() },
    )
    .await
    .unwrap();
    assert_eq!((artifact.id.as_str(), before), ("art_new", 0));
    assert_eq!(saved(&artifact, before)["new_version"], false);
    let made_one = fake
        .seen()
        .into_iter()
        .find(|one| one.method == "POST" && one.decoded_path() == "/v1/spaces/sp/artifacts")
        .unwrap()
        .json();
    assert_eq!(made_one["name"], "Q3  chart.png");
    assert_eq!(made_one["upload_id"], "up_1");
    assert_eq!(made_one["project_id"], "proj");
    assert_eq!(made_one["agent_id"], "scout");
    assert_eq!(made_one["thread_id"], "th");
    assert_eq!(made_one["path"], "out/chart.png");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_with_no_thread_always_makes_a_new_artifact() {
    let fake = space(json!([made("art_1", 2, "", "out/chart.png")])).await;
    let server = fake.signed_in("ada");
    let root = run_folder();
    let mut run = place(Some(root.path().to_path_buf()));
    run.thread.clear();

    let (artifact, before) = save(
        &server,
        &run,
        &json!({ "path": "out/chart.png" }),
        || async { String::new() },
    )
    .await
    .unwrap();
    assert_eq!((artifact.id.as_str(), before), ("art_new", 0));
    let seen = fake.seen();
    assert!(!seen.iter().any(|one| one.method == "GET"));
    let made_one = seen.last().unwrap().json();
    assert_eq!(made_one["name"], "chart.png");
    assert!(made_one.get("thread_id").is_none());
    assert!(made_one.get("project_id").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_that_cannot_happen_says_why() {
    let fake = fake_server::start(|seen, _| {
        if seen.method == "GET" {
            Reply::json(403, json!({ "error": "not_a_member", "message": "no" }))
        } else {
            Reply::json(500, json!({}))
        }
    })
    .await;
    let server = fake.signed_in("ada");
    let root = run_folder();
    let none = || async { String::new() };

    let code =
        |result: Result<(crate::artifacts::Artifact, u64), (String, String)>| result.unwrap_err().0;
    assert_eq!(
        code(
            save(
                &server,
                &place(None),
                &json!({ "path": "out/chart.png" }),
                none
            )
            .await
        ),
        "no_folder"
    );
    let run = place(Some(root.path().to_path_buf()));
    assert_eq!(
        code(save(&server, &run, &json!({ "path": "../x" }), none).await),
        "bad_path"
    );
    assert_eq!(
        code(save(&server, &run, &json!({ "path": "out/chart.png" }), none).await),
        "not_a_member"
    );
    let mut threadless = place(Some(root.path().to_path_buf()));
    threadless.thread.clear();
    assert_eq!(
        code(
            save(
                &server,
                &threadless,
                &json!({ "path": "out/chart.png" }),
                none
            )
            .await
        ),
        "artifacts_failed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn listing_shows_the_space_s_artifacts_or_only_this_agent_s() {
    let fake = space(json!([made("art_1", 2, "th", "out/chart.png")])).await;
    let server = fake.signed_in("ada");
    let run = place(None);

    let all = list(&server, &run, &json!({})).await.unwrap();
    assert_eq!(
        all["artifacts"],
        json!([{
            "id": "art_1",
            "name": "chart.png",
            "mime": "",
            "size": 0,
            "version": 2,
            "versions": 2,
            "agent_id": "scout",
            "thread_id": "th",
            "updated_at": "",
        }])
    );
    list(&server, &run, &json!({ "mine": true })).await.unwrap();
    let seen = fake.seen();
    assert!(!seen[0].decoded_path().contains("agent_id"));
    assert!(seen[1].decoded_path().contains("agent_id=scout"));
}
