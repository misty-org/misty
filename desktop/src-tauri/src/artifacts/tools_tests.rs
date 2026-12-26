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
        chat: "th".into(),
        account: "ada".into(),
        folder,
    }
}

fn store(root: &tempfile::TempDir) -> Store {
    Store::at(root.path().join("data/misty.db"))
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
        "Give a path inside your outputs/ folder."
    );
    let outside = root.path().join("secret.txt").display().to_string();
    assert_eq!(
        inside(&folder, &outside).unwrap_err(),
        "Only files in your outputs/ folder can be uploaded to artifacts."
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
        "Only files in your outputs/ folder can be uploaded to artifacts."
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
    assert_eq!(
        space_of(&json!({ "engine": { "space": "" }, "space_id": "sp" })),
        Some("sp".into())
    );
    assert_eq!(space_of(&json!({})), None);
}

use crate::artifacts::mod_tests::space_server;
use crate::artifacts::{create, Source, Tags};
use storage::store::Store;

async fn made(
    server: &crate::server_api::Server,
    name: &str,
    thread: &str,
    path: &str,
    body: &[u8],
) -> crate::artifacts::Artifact {
    let tags = Tags {
        agent_id: "scout",
        thread_id: thread,
        path,
        place: Default::default(),
    };
    create(
        server,
        "sp",
        &Source::Bytes(std::sync::Arc::new(body.to_vec())),
        name,
        "",
        &tags,
    )
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_opens_the_asked_version_into_the_artifacts_folder() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let first = made(&server, "Q3: plan.md", "th", "", b"first").await;
    for body in [b"second".as_slice(), b"third", b"fourth"] {
        crate::artifacts::add_version(
            &server,
            "sp",
            &first.id,
            &Source::Bytes(std::sync::Arc::new(body.to_vec())),
            None,
        )
        .await
        .unwrap();
    }
    let root = scratch();
    let run = place(Some(root.path().to_path_buf()));

    let read_back = read(&server, &run, &json!({ "id": first.id, "version": 2 }))
        .await
        .unwrap();
    let landed = root.path().join("artifacts/Q3  plan.md");
    assert_eq!(read_back["path"], landed.display().to_string());
    assert_eq!(read_back["version"], 2);
    assert_eq!(read_back["artifact"]["versions"], 4);
    assert_eq!(std::fs::read(&landed).unwrap(), b"second");

    let newest = read(&server, &run, &json!({ "id": first.id, "version": 0 }))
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
        read(&server, &place(None), &json!({ "id": first.id }))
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

#[test]
fn a_path_may_name_outputs_or_not() {
    assert_eq!(in_outputs(" outputs/chart.png "), "chart.png");
    assert_eq!(in_outputs("./outputs/deck/a.pdf"), "deck/a.pdf");
    assert_eq!(in_outputs("chart.png"), "chart.png");
}

fn run_folder() -> tempfile::TempDir {
    let root = scratch();
    std::fs::create_dir_all(root.path().join("outputs/charts")).unwrap();
    std::fs::write(root.path().join("outputs/charts/chart.png"), b"png").unwrap();
    root
}

#[tokio::test(flavor = "multi_thread")]
async fn uploading_an_output_again_makes_a_new_version_of_its_artifact() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let root = run_folder();
    let db = store(&root);
    let run = place(Some(root.path().to_path_buf()));

    let (first, before) = save(
        &server,
        &db,
        &run,
        &json!({ "path": "outputs/charts/chart.png", "name": "Q3: chart.png" }),
    )
    .await
    .unwrap();
    assert_eq!(before, 0);
    assert_eq!(first.name, "Q3  chart.png");
    assert_eq!(first.path, "charts/chart.png");
    assert_eq!(saved(&first, before)["new_version"], false);
    let made_one = fake
        .seen()
        .into_iter()
        .filter(|one| one.method == "POST" && one.decoded_path() == "/v1/spaces/sp/artifacts")
        .next_back()
        .unwrap()
        .json();
    assert!(made_one.get("project_id").is_none());
    assert!(made_one.get("agent_id").is_none());
    assert!(made_one.get("thread_id").is_none());
    assert_eq!(
        crate::artifacts::outputs::link_of(&db, "ada", "th", "charts/chart.png")
            .map(|link| link.version),
        Some(1)
    );

    let (again, before) = save(&server, &db, &run, &json!({ "path": "charts/chart.png" }))
        .await
        .unwrap();
    assert_eq!((again.id.as_str(), before), (first.id.as_str(), 1));
    let answer = saved(&again, before);
    assert_eq!(answer["new_version"], true);
    assert_eq!(answer["artifact"]["version"], 2);
    assert_eq!(
        storage.lock().unwrap().artifacts[&first.id].versions.len(),
        2
    );
    let version = fake
        .seen()
        .into_iter()
        .find(|one| one.path.ends_with("/versions"))
        .unwrap()
        .json();
    assert_eq!(version["version"], 2);
    assert!(version.get("thread_id").is_none());
    assert!(version.get("agent_id").is_none());

    let mut other = place(Some(root.path().to_path_buf()));
    other.chat = "another".into();
    let (separate, before) = save(&server, &db, &other, &json!({ "path": "charts/chart.png" }))
        .await
        .unwrap();
    assert_eq!(before, 0);
    assert_ne!(
        separate.id, first.id,
        "another chat's output is another artifact"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_never_overwrites_a_newer_version() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let root = run_folder();
    let db = store(&root);
    let run = place(Some(root.path().to_path_buf()));
    let (first, _) = save(&server, &db, &run, &json!({ "path": "charts/chart.png" }))
        .await
        .unwrap();
    crate::artifacts::add_version(
        &server,
        "sp",
        &first.id,
        &Source::Bytes(std::sync::Arc::new(b"theirs".to_vec())),
        None,
    )
    .await
    .unwrap();

    let (code, message) = save(&server, &db, &run, &json!({ "path": "charts/chart.png" }))
        .await
        .unwrap_err();
    assert_eq!(code, "artifact_moved_on");
    assert!(message.contains("artifacts_open") && message.contains(&first.id));
    assert_eq!(
        storage.lock().unwrap().artifacts[&first.id].versions.len(),
        2
    );

    let opened = open(&server, &db, &run, &json!({ "id": first.id }))
        .await
        .unwrap();
    assert_eq!(opened["path"], "outputs/charts/chart.png");
    assert_eq!(opened["version"], 2);
    assert_eq!(
        std::fs::read(root.path().join("outputs/charts/chart.png")).unwrap(),
        b"theirs"
    );
    let (third, before) = save(&server, &db, &run, &json!({ "path": "charts/chart.png" }))
        .await
        .unwrap();
    assert_eq!(
        (third.id.as_str(), before, third.current_version),
        (first.id.as_str(), 2, 3)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn opening_an_artifact_brings_it_into_outputs_linked_to_it() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let theirs = made(&server, "plan.md", "elsewhere", "plan.md", b"plan").await;
    let root = run_folder();
    std::fs::write(root.path().join("outputs/plan.md"), b"mine").unwrap();
    let db = store(&root);
    let run = place(Some(root.path().to_path_buf()));

    let opened = open(&server, &db, &run, &json!({ "id": theirs.id }))
        .await
        .unwrap();
    assert_eq!(opened["path"], "outputs/plan (2).md");
    assert_eq!(
        std::fs::read(root.path().join("outputs/plan (2).md")).unwrap(),
        b"plan"
    );
    assert_eq!(
        std::fs::read(root.path().join("outputs/plan.md")).unwrap(),
        b"mine"
    );
    std::fs::write(root.path().join("outputs/plan (2).md"), b"plan, edited").unwrap();
    let (artifact, before) = save(&server, &db, &run, &json!({ "path": "plan (2).md" }))
        .await
        .unwrap();
    assert_eq!((artifact.id.as_str(), before), (theirs.id.as_str(), 1));

    let again = open(&server, &db, &run, &json!({ "id": theirs.id }))
        .await
        .unwrap();
    assert_eq!(
        again["path"], "outputs/plan (2).md",
        "the same output, not a copy"
    );
    assert_eq!(
        open(&server, &db, &run, &json!({ "id": " " }))
            .await
            .unwrap_err()
            .0,
        "bad_input"
    );
    assert_eq!(
        open(&server, &db, &place(None), &json!({ "id": theirs.id }))
            .await
            .unwrap_err()
            .0,
        "no_folder"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn secrets_dependencies_and_build_output_never_upload() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let root = run_folder();
    for path in [
        ".env",
        "node_modules/x/index.js",
        "dist/app.js",
        "server.pem",
    ] {
        let file = root.path().join("outputs").join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"no").unwrap();
    }
    let db = store(&root);
    let run = place(Some(root.path().to_path_buf()));
    let before = fake.seen().len();
    for path in [
        ".env",
        "node_modules/x/index.js",
        "dist/app.js",
        "server.pem",
    ] {
        let (code, message) = save(&server, &db, &run, &json!({ "path": path }))
            .await
            .unwrap_err();
        assert_eq!(code, "never_uploaded", "{path}");
        assert!(message.contains(path), "{message}");
    }
    assert_eq!(fake.seen().len(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_that_cannot_happen_says_why() {
    let fake = fake_server::start(|_, _| Reply::json(500, json!({}))).await;
    let server = fake.signed_in("ada");
    let root = run_folder();
    let db = store(&root);

    let code =
        |result: Result<(crate::artifacts::Artifact, u64), (String, String)>| result.unwrap_err().0;
    assert_eq!(
        code(
            save(
                &server,
                &db,
                &place(None),
                &json!({ "path": "charts/chart.png" })
            )
            .await
        ),
        "no_folder"
    );
    let run = place(Some(root.path().to_path_buf()));
    assert_eq!(
        code(save(&server, &db, &run, &json!({ "path": "../x" })).await),
        "bad_path"
    );
    assert_eq!(
        code(save(&server, &db, &run, &json!({ "path": "charts/missing.png" })).await),
        "bad_path"
    );
    assert_eq!(
        code(save(&server, &db, &run, &json!({ "path": "charts/chart.png" })).await),
        "artifacts_failed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn listing_shows_the_space_s_artifacts_or_only_this_agent_s() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let one = made(&server, "chart.png", "th", "out/chart.png", b"png").await;
    let run = place(None);

    let all = list(&server, &run, &json!({})).await.unwrap();
    assert_eq!(all["artifacts"][0]["id"], one.id);
    assert_eq!(all["artifacts"][0]["name"], "chart.png");
    assert_eq!(all["artifacts"][0]["mime"], "image/png");
    assert_eq!(all["artifacts"][0]["size"], 3);
    assert_eq!(all["artifacts"][0]["version"], 1);
    list(&server, &run, &json!({ "mine": true })).await.unwrap();
    let listed: Vec<String> = fake
        .seen()
        .into_iter()
        .filter(|one| one.method == "GET")
        .map(|one| one.decoded_path())
        .collect();
    assert!(!listed[0].contains("project_id") && !listed[0].contains("agent_id"));
    assert!(listed.iter().any(|path| path.contains("agent_id=scout")));
}
