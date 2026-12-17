// Counterpart to misty-server's TestPairedHerdrThroughPostgres. Only the
// bootstrap proof and temporary host session tokens use the stdin pipe.
// All terminal requests and output cross the two authenticated WebSockets.
use super::*;
use std::io::{BufRead, Write};

#[test]
#[ignore = "run misty-server/scripts/test-paired-herdr.sh"]
fn authenticated_server() {
    let dir = PathBuf::from(std::env::var_os("MISTY_TEST_PAIRED_HOME").unwrap());
    assert_eq!(std::env::current_exe().unwrap(), dir.join("test-host"));
    assert_eq!(std::env::var_os("MISTY_DATA_ROOT").unwrap(), dir);
    assert_eq!(std::env::var_os("HOME").unwrap(), dir);
    assert!(dir.starts_with(std::fs::canonicalize("/tmp").unwrap()));
    let api = std::env::var("MISTY_FIXTURE_URL").unwrap();
    let url = url::Url::parse(&api).unwrap();
    assert_eq!(url.scheme(), "http");
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert!(url.port().is_some());
    let account = std::env::var("MISTY_FIXTURE_USER").unwrap();
    let device = std::env::var("MISTY_FIXTURE_VIEWER").unwrap();
    let key = std::env::var("MISTY_FIXTURE_JKT").unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _clients) = device_fixture(&dir, &runtime, &api, &account);
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            notices: Some(false),
            sounds: Some(false),
            ..Default::default()
        })
        .unwrap();
    let project = tempfile::tempdir_in("/tmp").unwrap();
    let folder = project.path().canonicalize().unwrap();
    remote
        .engines
        .add_test_project(&account, folder.clone(), None);
    remote.trust(device.clone(), key).unwrap();
    wire_paired_realtime(&remote);
    let proof = remote
        .realtime
        .proof("POST", &format!("{api}/me/sessions/host"), None)
        .unwrap();
    println!("\nHOST_PROOF {proof}");
    std::io::stdout().flush().unwrap();
    let mut lines = std::io::stdin().lock().lines();
    let tokens: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    remote
        .realtime
        .keep(
            api,
            account.clone(),
            tokens["access_token"].as_str().unwrap().into(),
            tokens["refresh_token"].as_str().unwrap().into(),
        )
        .unwrap();
    remote.realtime.start(runtime.handle());
    println!("HOST_PROJECT {}", folder.display());
    std::io::stdout().flush().unwrap();
    for line in lines {
        match line.unwrap().as_str() {
            "revoke" => {
                remote
                    .trust(
                        device.clone(),
                        ProofKey::generate().unwrap().thumbprint().into(),
                    )
                    .unwrap();
                // Force fresh output so the existing subscription must re-check trust.
                for term in remote
                    .terminals
                    .list_paired(crate::terminals::PAIRED_PREFIX)
                {
                    remote
                        .terminals
                        .write(&term.id, b"printf 'AFTER_REVOKE\\n'\r".to_vec())
                        .unwrap();
                }
            }
            "stop" => break,
            _ => panic!("unexpected fixture control"),
        }
    }
    remote.realtime.end();
    remote.close_all_streams();
    for term in remote
        .terminals
        .list_paired(crate::terminals::PAIRED_PREFIX)
    {
        assert_eq!(term.folder, folder);
        let owner = protocol::TuiOwner {
            account: account.clone(),
            profile: term.id.split_once("herdr-").unwrap().0.to_owned(),
            window_id: "paired".into(),
            space: None,
        };
        let (program, env) = crate::terminals::isolated_tui(&owner, &folder);
        remote.terminals.close(&term.id);
        let stopped = Command::new(program)
            .current_dir(&folder)
            .env_clear()
            .envs(env)
            .args(["server", "stop"])
            .output()
            .unwrap();
        assert!(stopped.status.success());
    }
}
