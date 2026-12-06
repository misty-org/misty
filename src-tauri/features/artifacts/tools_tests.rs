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
        project: String::new(),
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

use crate::artifacts::mod_tests::{keys, space_server};
use crate::artifacts::{create, Keys, Source, Tags};

async fn made(server: &crate::server_api::Server, keys: &Keys, name: &str, thread: &str, path: &str, body: &[u8]) -> crate::artifacts::Artifact {
    let tags = Tags {
        agent_id: "scout",
        thread_id: thread,
        project_id: "prj",
        path,
    };
    create(server, keys, "sp", &Source::Bytes(std::sync::Arc::new(body.to_vec())), name, "", &tags)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_opens_the_asked_version_into_the_artifacts_folder() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    let first = made(&server, &keys, "Q3: plan.md", "th", "", b"first").await;
    for body in [b"second".as_slice(), b"third", b"fourth"] {
        crate::artifacts::add_version(&server, &keys, "sp", &first.id, &Source::Bytes(std::sync::Arc::new(body.to_vec())), "", "")
            .await
            .unwrap();
    }
    let root = scratch();
    let run = place(Some(root.path().to_path_buf()));

    let read_back = read(&server, &keys, &run, &json!({ "id": first.id, "version": 2 }))
        .await
        .unwrap();
    let landed = root.path().join("artifacts/Q3  plan.md");
    assert_eq!(read_back["path"], landed.display().to_string());
    assert_eq!(read_back["version"], 2);
    assert_eq!(read_back["artifact"]["versions"], 4);
    assert_eq!(std::fs::read(&landed).unwrap(), b"second");

    let newest = read(&server, &keys, &run, &json!({ "id": first.id, "version": 0 }))
        .await
        .unwrap();
    assert_eq!(newest["version"], 4);
    assert_eq!(std::fs::read(&landed).unwrap(), b"fourth");

    assert_eq!(read(&server, &keys, &run, &json!({ "id": " " })).await.unwrap_err().0, "bad_input");
    assert_eq!(read(&server, &keys, &place(None), &json!({ "id": first.id })).await.unwrap_err().0, "no_folder");
    assert_eq!(read(&server, &keys, &run, &json!({ "id": "art_9" })).await.unwrap_err().0, "not_found");
    let mut elsewhere = place(Some(root.path().to_path_buf()));
    elsewhere.project = "other".into();
    assert_eq!(read(&server, &keys, &elsewhere, &json!({ "id": first.id })).await.unwrap_err().0, "not_found");
}

fn run_folder() -> tempfile::TempDir {
    let root = scratch();
    std::fs::create_dir_all(root.path().join("out")).unwrap();
    std::fs::write(root.path().join("out/chart.png"), b"png").unwrap();
    root
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_the_thread_s_own_file_again_makes_a_new_version() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    made(&server, &keys, "chart.png", "elsewhere", "out/chart.png", b"old").await;
    let mine = made(&server, &keys, "chart.png", "th", "out/chart.png", b"old").await;
    let root = run_folder();
    let run = place(Some(root.path().to_path_buf()));
    let asked_project = std::sync::atomic::AtomicBool::new(false);

    let (artifact, before) = save(&server, &keys, &run, &json!({ "path": "out/chart.png" }), || async {
        asked_project.store(true, std::sync::atomic::Ordering::SeqCst);
        "prj".to_owned()
    })
    .await
    .unwrap();
    assert_eq!((artifact.id.as_str(), before), (mine.id.as_str(), 1));
    assert!(!asked_project.load(std::sync::atomic::Ordering::SeqCst));
    let answer = saved(&artifact, before);
    assert_eq!(answer["new_version"], true);
    assert_eq!(answer["artifact"]["version"], 2);
    assert_eq!(storage.lock().unwrap().artifacts[&mine.id].versions.len(), 2);

    let seen = fake.seen();
    assert!(seen.iter().any(|one| one.method == "GET" && one.decoded_path().contains("thread_id=th")));
    let version = seen.iter().find(|one| one.path.ends_with("/versions")).unwrap().json();
    assert_eq!(version["version"], 2);
    assert_eq!(version["agent_id"], "scout");
    assert_eq!(version["thread_id"], "th");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_new_to_this_thread_becomes_a_sealed_artifact_of_its_project() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    made(&server, &keys, "chart.png", "elsewhere", "out/chart.png", b"old").await;
    made(&server, &keys, "older.png", "th", "out/older.png", b"old").await;
    let root = run_folder();
    let run = place(Some(root.path().to_path_buf()));

    let (artifact, before) = save(&server, &keys, &run, &json!({ "path": "out/chart.png", "name": "Q3: chart.png" }), || async {
        "prj".to_owned()
    })
    .await
    .unwrap();
    assert_eq!(before, 0);
    assert_eq!(artifact.name, "Q3  chart.png");
    assert_eq!(artifact.path, "out/chart.png");
    assert_eq!(artifact.project_id, "prj");
    assert_eq!(saved(&artifact, before)["new_version"], false);
    let made_one = fake
        .seen()
        .into_iter()
        .filter(|one| one.method == "POST" && one.decoded_path() == "/v1/spaces/sp/artifacts")
        .last()
        .unwrap()
        .json();
    assert_eq!(made_one["project_id"], "prj");
    assert_eq!(made_one["agent_id"], "scout");
    assert_eq!(made_one["thread_id"], "th");
    assert!(made_one.get("name").is_none() && made_one.get("path").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_with_no_thread_always_makes_a_new_artifact() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    made(&server, &keys, "chart.png", "", "out/chart.png", b"old").await;
    let root = run_folder();
    let mut run = place(Some(root.path().to_path_buf()));
    run.thread.clear();
    let before_save = fake.seen().len();

    let (artifact, before) = save(&server, &keys, &run, &json!({ "path": "out/chart.png" }), || async { "prj".to_owned() })
        .await
        .unwrap();
    assert_eq!(before, 0);
    assert_eq!(artifact.name, "chart.png");
    let seen = fake.seen();
    assert!(!seen[before_save..].iter().any(|one| one.method == "GET"));
    assert!(seen.last().unwrap().json().get("thread_id").is_none());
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
    let keys = keys();
    let root = run_folder();
    let none = || async { String::new() };

    let code = |result: Result<(crate::artifacts::Artifact, u64), (String, String)>| result.unwrap_err().0;
    assert_eq!(code(save(&server, &keys, &place(None), &json!({ "path": "out/chart.png" }), none).await), "no_folder");
    let run = place(Some(root.path().to_path_buf()));
    assert_eq!(code(save(&server, &keys, &run, &json!({ "path": "../x" }), none).await), "bad_path");
    assert_eq!(code(save(&server, &keys, &run, &json!({ "path": "out/chart.png" }), none).await), "not_a_member");
    let mut threadless = place(Some(root.path().to_path_buf()));
    threadless.thread.clear();
    assert_eq!(code(save(&server, &keys, &threadless, &json!({ "path": "out/chart.png" }), none).await), "artifacts_failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn listing_shows_the_project_s_artifacts_or_only_this_agent_s() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    let one = made(&server, &keys, "chart.png", "th", "out/chart.png", b"png").await;
    let mut run = place(None);
    run.project = "prj".into();

    let all = list(&server, &keys, &run, &json!({})).await.unwrap();
    assert_eq!(all["artifacts"][0]["id"], one.id);
    assert_eq!(all["artifacts"][0]["name"], "chart.png");
    assert_eq!(all["artifacts"][0]["mime"], "image/png");
    assert_eq!(all["artifacts"][0]["size"], 3);
    assert_eq!(all["artifacts"][0]["version"], 1);
    list(&server, &keys, &run, &json!({ "mine": true })).await.unwrap();
    let listed: Vec<String> = fake
        .seen()
        .into_iter()
        .filter(|one| one.method == "GET")
        .map(|one| one.decoded_path())
        .collect();
    assert!(listed[0].contains("project_id=prj") && !listed[0].contains("agent_id"));
    assert!(listed.iter().any(|path| path.contains("agent_id=scout")));
}
