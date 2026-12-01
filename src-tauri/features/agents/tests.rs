use super::*;

#[tokio::test]
async fn folder_scopes_list_only_inside_the_chosen_folder() {
    let state = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("Reports")).unwrap();
    fs::write(folder.path().join("Reports/q3.txt"), "Revenue grew").unwrap();
    fs::write(folder.path().join("notes.md"), "Plan").unwrap();
    fs::write(folder.path().join(".secret"), "hidden").unwrap();
    let service = AgentService {
        database_path: state.path().join("misty.db"),
    };
    let scope = service
        .share_folder(folder.path().to_path_buf(), &[])
        .await
        .unwrap();
    let again = service
        .share_folder(folder.path().to_path_buf(), &[])
        .await
        .unwrap();
    assert_eq!(scope["id"], again["id"], "a folder is granted once");
    let id = scope["id"].as_str().unwrap().to_owned();
    let root = service
        .list_scoped_files(ListScopedFilesRequest {
            scope_id: id.clone(),
            relative_path: String::new(),
        })
        .await
        .unwrap();
    let names: Vec<_> = root["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["relativePath"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, vec!["Reports", "notes.md"]);
    let nested = service
        .list_scoped_files(ListScopedFilesRequest {
            scope_id: id.clone(),
            relative_path: "Reports".into(),
        })
        .await
        .unwrap();
    assert_eq!(nested["entries"][0]["relativePath"], "Reports/q3.txt");
    for outside in ["..", "../..", "/etc"] {
        assert!(service
            .list_scoped_files(ListScopedFilesRequest {
                scope_id: id.clone(),
                relative_path: outside.into(),
            })
            .await
            .is_err());
    }
    let document = service
        .scoped_document_path(PrepareScopedAgentDocumentRequest {
            scope_id: id,
            relative_path: "Reports/q3.txt".into(),
        })
        .await
        .unwrap();
    assert!(document.ends_with("Reports/q3.txt"));
}

async fn shared(folder: &Path) -> (tempfile::TempDir, AgentService, String) {
    let state = tempfile::tempdir().unwrap();
    let service = AgentService {
        database_path: state.path().join("misty.db"),
    };
    let scope = service
        .share_folder(folder.to_path_buf(), &[])
        .await
        .unwrap();
    let id = scope["id"].as_str().unwrap().to_owned();
    (state, service, id)
}

#[tokio::test]
async fn a_shared_folder_is_named_found_and_revoked() {
    let folder = tempfile::tempdir().unwrap();
    let (_state, service, id) = shared(folder.path()).await;
    let name = folder.path().file_name().unwrap().to_string_lossy();
    assert_eq!(service.folder_name(id.clone()).await.unwrap(), name);
    assert_eq!(
        service.folder_root(id.clone()).await.unwrap(),
        canonical(folder.path()).unwrap()
    );
    let snapshot = service.device_snapshot().await.unwrap();
    assert_eq!(snapshot["version"], 2);
    assert_eq!(snapshot["scopes"][0]["id"], id.as_str());
    assert_eq!(snapshot["scopes"][0]["kind"], "local_folder");
    service.restore_folder_grants();
    service.revoke_folder_scope(id.clone()).await.unwrap();
    assert!(service.folder_name(id.clone()).await.is_err());
    assert!(service.folder_root(id.clone()).await.is_err());
    service.revoke_folder_scope(id).await.unwrap();
    assert_eq!(
        service.device_snapshot().await.unwrap()["scopes"],
        json!([])
    );
}

#[tokio::test]
async fn a_file_cannot_be_shared_as_a_folder() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("one.txt");
    fs::write(&file, "x").unwrap();
    let service = AgentService {
        database_path: folder.path().join("misty.db"),
    };
    assert!(service.share_folder(file, &[]).await.is_err());
    assert!(service
        .share_folder(folder.path().join("missing"), &[])
        .await
        .is_err());
}

#[tokio::test]
async fn folder_changes_are_allowed_per_chat_and_carried_from_a_draft() {
    let folder = tempfile::tempdir().unwrap();
    let (_state, service, id) = shared(folder.path()).await;
    assert!(
        !service
            .folder_changes_allowed("draft".into(), id.clone())
            .await
    );
    service
        .allow_folder_changes("draft".into(), id.clone())
        .await
        .unwrap();
    assert!(
        service
            .folder_changes_allowed("draft".into(), id.clone())
            .await
    );
    service
        .adopt_folder_changes("draft".into(), "chat-1".into())
        .await
        .unwrap();
    assert!(
        !service
            .folder_changes_allowed("draft".into(), id.clone())
            .await
    );
    assert!(
        service
            .folder_changes_allowed("chat-1".into(), id.clone())
            .await
    );
    service
        .stop_folder_changes("chat-1".into(), Some("other".into()))
        .await
        .unwrap();
    assert!(
        service
            .folder_changes_allowed("chat-1".into(), id.clone())
            .await
    );
    service
        .stop_folder_changes("chat-1".into(), None)
        .await
        .unwrap();
    assert!(
        !service
            .folder_changes_allowed("chat-1".into(), id.clone())
            .await
    );
    service
        .allow_folder_changes("chat-2".into(), id.clone())
        .await
        .unwrap();
    service.revoke_folder_scope(id.clone()).await.unwrap();
    assert!(!service.folder_changes_allowed("chat-2".into(), id).await);
}

#[tokio::test]
async fn a_listing_puts_folders_first_and_stops_at_its_limit() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("zeta")).unwrap();
    for index in 0..SCOPED_LISTING_LIMIT + 3 {
        fs::write(folder.path().join(format!("f{index:04}.txt")), "x").unwrap();
    }
    let (_state, service, id) = shared(folder.path()).await;
    let listed = service
        .list_scoped_files(ListScopedFilesRequest {
            scope_id: id.clone(),
            relative_path: "/".into(),
        })
        .await
        .unwrap();
    assert_eq!(listed["truncated"], true);
    let entries = listed["entries"].as_array().unwrap();
    assert_eq!(entries.len(), SCOPED_LISTING_LIMIT);
    let first_file = entries
        .iter()
        .position(|entry| entry["directory"] == false)
        .unwrap();
    assert!(entries[..first_file]
        .iter()
        .all(|entry| entry["size"].is_null()));
    assert!(entries[first_file..].iter().all(|entry| entry["size"] == 1));
    assert!(service
        .list_scoped_files(ListScopedFilesRequest {
            scope_id: id.clone(),
            relative_path: "f0000.txt".into(),
        })
        .await
        .is_err());
    assert!(service
        .list_scoped_files(ListScopedFilesRequest {
            scope_id: "scope_missing".into(),
            relative_path: String::new(),
        })
        .await
        .is_err());
}

#[test]
fn errors_become_database_errors() {
    assert!(matches!(
        io_error(std::io::Error::other("x")),
        rusqlite::Error::ToSqlConversionFailure(_)
    ));
    assert!(validation_error("bad").to_string().contains("bad"));
}
