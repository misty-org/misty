// SPDX-License-Identifier: Apache-2.0

//! Authorship attached at the order and conformed on apply — `docs/175` §5, ADR-070.
//!
//! Every guard here drives the production order ([`ServerSession`]) and the production replica
//! ([`ClientSession::receive`]): a participant is admitted with a profile, commits, and the
//! arrival everybody else applies is the one the order built. The mutations that drove each guard
//! red are recorded in the commit message.

use misty_docs_model::v1::Document;

use crate::protocol::Profile;

fn profile(id: &str, name: &str) -> Profile {
    Profile::new(id, name)
}

/// **A submission has no author field** — the `152` §2b method, applied to edits: a claim with
/// nowhere to be written is unexpressible rather than merely rejected. If somebody adds one, the
/// relay would have to start *checking* it, which `docs/175` §5.1 explains it cannot do.
#[test]
fn a_submission_has_nowhere_to_claim_an_author() {
    let source = include_str!("protocol.rs");
    let start = source
        .find("pub struct Submission {")
        .expect("the declaration");
    let body = &source[start..start + source[start..].find("\n}").expect("its end")];
    for claim in ["author", "profile", "identity", "name"] {
        let fields: Vec<_> = body
            .lines()
            .filter(|line| line.trim_start().starts_with("pub "))
            .filter(|line| line.contains(claim))
            .collect();
        assert!(
            fields.is_empty(),
            "`Submission` declares {fields:?}: a sender must not be able to state who wrote a \
             chunk. The relay attaches it (`Arrival::author`)."
        );
    }
}

#[test]
fn profile_bounds_are_refusals_naming_the_field() {
    use crate::protocol::ProfileField;
    assert_eq!(profile("", "Ada").check(), Err(ProfileField::Id));
    assert_eq!(
        profile(&"x".repeat(129), "Ada").check(),
        Err(ProfileField::Id)
    );
    assert_eq!(profile("u", " ").check(), Err(ProfileField::Name));
    assert_eq!(
        profile("u", &"n".repeat(256)).check(),
        Err(ProfileField::Name)
    );
    let mut p = profile("u", "Ada");
    p.initials = Some("ABCDEFGHI".to_owned());
    assert_eq!(p.check(), Err(ProfileField::Initials));
    p.initials = Some("AL".to_owned());
    p.color = Some("red".to_owned());
    assert_eq!(p.check(), Err(ProfileField::Color));
    p.color = Some("#3355c4".to_owned());
    for refused in [
        "http://cdn.example/a.png",
        "javascript:alert(1)",
        "https://user:pw@cdn.example/a.png",
        "data:text/html,hi",
    ] {
        p.avatar_url = Some(refused.to_owned());
        assert_eq!(p.check(), Err(ProfileField::AvatarUrl), "{refused}");
    }
    p.avatar_url = Some(format!("https://cdn.example/{}", "a".repeat(1100)));
    assert_eq!(p.check(), Err(ProfileField::AvatarUrl));
    p.avatar_url = Some("https://cdn.example/ada.png".to_owned());
    assert_eq!(p.check(), Ok(()));
    p.avatar_url = Some("data:image/png;base64,AAAA".to_owned());
    assert_eq!(p.check(), Ok(()));
}
