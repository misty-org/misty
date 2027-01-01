use misty_core::files::Access;

use super::*;
use crate::starts::kept_out;
use crate::starts::SendRequest;
use serde_json::Value;

fn has(list: &Value, wanted: &str) -> bool {
    list.as_array()
        .unwrap()
        .iter()
        .any(|item| item.as_str().unwrap() == wanted)
}

#[test]
fn runs_cannot_read_other_chats_or_what_no_engine_may() {
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
    let req = SendRequest::for_test("/work/space", "hi");
    let mut settings = folder_sandbox_settings(&[]);
    keep_out(&mut settings, &req).unwrap();
    assert_eq!(
        settings["permissions"]["blockWritesOutsideWorkingDirectories"],
        true
    );
    let unread = &settings["sandbox"]["filesystem"]["denyRead"];
    let stores = crate::starts::transcripts::chat_stores();
    for path in stores
        .iter()
        .map(|store| &store.path)
        .chain(&kept_out::places())
    {
        assert!(has(unread, &path.to_string_lossy()), "{path:?}");
    }

    let mut plain = serde_json::json!({});
    keep_out(&mut plain, &req).unwrap();
    assert!(plain.get("sandbox").is_none());
    assert_eq!(
        plain["permissions"]["deny"],
        settings["permissions"]["deny"]
    );
}

#[test]
fn a_chat_reads_its_own_folder_in_misty_s_data() {
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
    let places = kept_out::places();
    let chats = places
        .iter()
        .find(|place| place.ends_with("chats"))
        .unwrap();
    let own = chats.join("sess_1").to_string_lossy().into_owned();
    let mut settings = folder_sandbox_settings(&[]);
    std::fs::create_dir_all(&own).unwrap();
    keep_out(&mut settings, &SendRequest::for_test(&own, "hi")).unwrap();
    assert!(has(&settings["sandbox"]["filesystem"]["allowRead"], &own));
    let rules = settings["permissions"]["deny"].as_array().unwrap();
    assert!(rules
        .iter()
        .all(|rule| !rule.as_str().unwrap().contains("/chats/sess_1/")
            && !rule.as_str().unwrap().contains("/chats/**")));
}

#[test]
fn closed_folders_are_denied_by_rule_and_by_the_sandbox() {
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
    let req = SendRequest {
        closed_folders: vec![
            ("/data/shut".into(), Access::Read),
            ("/data/look".into(), Access::Write),
        ],
        ..SendRequest::for_test("/work/space", "hi")
    };
    let mut settings = folder_sandbox_settings(&[]);
    keep_out(&mut settings, &req).unwrap();
    let rules = &settings["permissions"]["deny"];
    for rule in [
        "Read(//data/shut/**)",
        "Edit(//data/shut/**)",
        "Edit(//data/look/**)",
    ] {
        assert!(has(rules, rule), "{rule}");
    }
    assert!(!has(rules, "Read(//data/look/**)"));
    let filesystem = &settings["sandbox"]["filesystem"];
    assert!(has(&filesystem["denyRead"], "/data/shut"));
    assert!(!has(&filesystem["denyRead"], "/data/look"));
    assert_eq!(
        filesystem["denyWrite"],
        serde_json::json!(["/data/shut", "/data/look"])
    );
}

#[cfg(unix)]
#[test]
fn only_mistys_own_socket_is_open_by_its_real_path() {
    let temp = tempfile::tempdir().unwrap();
    let real = temp.path().canonicalize().unwrap().join("real");
    std::fs::create_dir(&real).unwrap();
    let linked = temp.path().join("linked");
    std::os::unix::fs::symlink(&real, &linked).unwrap();

    let socket = real_socket(&linked.join("host-api.sock"));
    let settings = sandbox_settings(&[], socket);
    let network = &settings["sandbox"]["network"];
    let wanted = real.join("host-api.sock");
    assert_eq!(
        *network,
        serde_json::json!({ "allowUnixSockets": [wanted], "allowAllUnixSockets": false })
    );

    let none = sandbox_settings(&[], None);
    assert_eq!(
        none["sandbox"]["network"],
        serde_json::json!({ "allowUnixSockets": [], "allowAllUnixSockets": false })
    );
}
