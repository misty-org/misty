use super::*;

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
    let again = service
        .share_folder(folder.path().to_path_buf(), &[])
        .await
        .unwrap();
    assert_eq!(again["id"], id.as_str(), "a folder is granted once");
    let snapshot = service.device_snapshot().await.unwrap();
    assert_eq!(snapshot["version"], 2);
    assert_eq!(snapshot["scopes"][0]["id"], id.as_str());
    assert_eq!(snapshot["scopes"][0]["kind"], "local_folder");
    service.restore_folder_grants();
    service.revoke_folder_scope(id.clone()).await.unwrap();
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
