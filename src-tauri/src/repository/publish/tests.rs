//! Adapted from SourceControlRepositoryService.test.ts. The provider
//! boundary is replaced. The checkout, window registry and database are real.
use super::*;

use serde_json::{json, Value};
use std::cell::Cell;

const ACCOUNT: &str = "local-user";

tokio::task_local! { static WRITES:Cell<u32>; }
pub(super) fn request(
    provider: Provider,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    assert_eq!(provider, Provider::Github);
    match path {
        "user" => {
            assert!(body.is_none());
            Ok(json!({"login":"alice"}))
        }
        "user/repos" => {
            WRITES.with(|w| w.set(w.get() + 1));
            let payload = body.unwrap();
            assert_eq!(payload["private"], true);
            let name = payload["name"].as_str().unwrap();
            match name {
                "lost" => return Err("private error".into()),
                "switched" => app_windows::set_scope("https://local|changed"),
                "review" => {}
                _ => panic!("unexpected publication"),
            }
            Ok(
                json!({"id":123,"owner":{"login":"alice"},"private":true,"full_name":format!("alice/{name}"),"html_url":format!("https://github.com/alice/{name}")}),
            )
        }
        _ => panic!("unexpected endpoint"),
    }
}

#[test]
fn publishing_requires_one_owned_personal_space_even_when_the_window_is_current() {
    let spaces: Memberships = serde_json::from_value(json!({"spaces":[
        {"id":"team","owner_user_id":ACCOUNT},
        {"id":"another","owner_user_id":"else","is_personal":true},
        {"id":"mine","owner_user_id":ACCOUNT,"is_personal":true},
        {"id":"duplicate","owner_user_id":ACCOUNT,"is_personal":true},
        {"id":"duplicate","owner_user_id":ACCOUNT}
    ]}))
    .unwrap();
    for id in ["team", "another", "duplicate", "missing"] {
        assert!(!spaces.owns(id, ACCOUNT));
    }
    assert!(spaces.owns("mine", ACCOUNT));
}

#[test]
fn only_literal_account_repository_and_remote_names_are_accepted() {
    for name in [
        "",
        "-other",
        ".git",
        "x.GiT",
        "../project",
        "org/project",
        "one..two",
        "x.",
        "a:b",
        "mal\nformed",
        "a b",
        "?",
        "x@host",
        "🔒",
    ] {
        assert!(!valid_slug(name), "{name}");
        assert!(!valid_remote(name), "{name}");
    }
    assert!(valid_slug("safe_name.2"));
    assert!(valid_remote("upstream_1"));
    assert!(!valid_slug(&"z".repeat(101)));
    assert!(!valid_remote(&"z".repeat(64)));
    assert!(serde_json::from_str::<Visibility>("\"internal\"").is_err());
    assert!(serde_json::from_str::<Protocol>("\"file\"").is_err());
    assert!(serde_json::from_str::<Provider>("\"custom\"").is_err());
}

