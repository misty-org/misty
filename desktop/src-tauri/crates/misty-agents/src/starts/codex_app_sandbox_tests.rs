use super::*;
use crate::starts::kept_out;
use crate::starts::SendRequest;

#[test]
fn the_profile_denies_every_chat_store_and_keeps_extra_folders_writable() {
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
    let req = SendRequest {
        permission: Some("bypass".into()),
        additional_dirs: vec!["/data/shared".into(), "/work/space".into()],
        ..SendRequest::for_test("/work/space", "hi")
    };
    let profile = profile(&req);
    assert_eq!(profile["extends"], ":workspace");
    let filesystem = profile["filesystem"].as_object().unwrap();
    assert_eq!(filesystem["/data/shared"], "write");
    assert!(!filesystem.contains_key("/work/space"));
    for store in crate::starts::transcripts::chat_stores() {
        assert_eq!(filesystem[store.path.to_string_lossy().as_ref()], "deny");
    }
}

#[test]
fn every_mode_starts_with_the_rules() {
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
    for mode in [
        Some("bypass"),
        Some("auto"),
        Some("plan"),
        Some("read-only"),
        None,
    ] {
        let req = SendRequest {
            permission: mode.map(str::to_owned),
            ..SendRequest::for_test("/work/space", "hi")
        };
        let config = permission_profile(&req).unwrap();
        assert_eq!(config["default_permissions"], PROFILE, "{mode:?}");
    }
}

#[test]
fn a_chat_reaches_its_own_folder_in_misty_s_data_and_nothing_beside_it() {
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
    let places = kept_out::places();
    let chats = places
        .iter()
        .find(|place| place.ends_with("chats"))
        .unwrap();
    let own = chats.join("sess_1").to_string_lossy().into_owned();
    let profile = profile(&SendRequest::for_test(&own, "hi"));
    assert_eq!(profile["filesystem"][&own], "write");
    assert_eq!(profile["filesystem"][chats.to_str().unwrap()], "deny");
}

#[test]
fn the_profile_keeps_codex_out_of_closed_folders() {
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
    use misty_core::files::Access;
    let req = SendRequest {
        permission: Some("bypass".into()),
        additional_dirs: vec!["/data".into()],
        closed_folders: vec![
            ("/data/shut".into(), Access::Read),
            ("/data/look".into(), Access::Write),
            ("/data/shut/look".into(), Access::Write),
        ],
        ..SendRequest::for_test("/work/space", "hi")
    };
    let profile = profile(&req);
    let filesystem = profile["filesystem"].as_object().unwrap();
    assert_eq!(filesystem["/data"], "write");
    assert_eq!(filesystem["/data/shut"], "deny");
    assert_eq!(filesystem["/data/look"], "read");
    assert!(!filesystem.contains_key("/data/shut/look"));
}
