use super::super::testing::{far_place, indexed, opened};
use super::*;

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn request(service: &str, options: &[(&str, &str)], secrets: &[(&str, &str)]) -> CloudRequest {
    CloudRequest {
        id: None,
        service: service.into(),
        name: "Changed".into(),
        root: String::new(),
        options: map(options),
        secrets: map(secrets),
        contents: false,
    }
}

#[test]
fn a_secret_left_empty_stays_the_one_that_is_saved() {
    let was = map(&[("endpoint", "https://nas.test/dav/")]);
    let saved = map(&[("username", "me"), ("password", "old")]);
    let asked = request(
        "webdav",
        &[("endpoint", "https://nas.test/dav")],
        &[("password", "new")],
    );
    assert_eq!(
        kept_secrets(saved, &was, &asked).unwrap(),
        map(&[("username", "me"), ("password", "new")])
    );
}

#[test]
fn a_saved_secret_never_goes_to_another_address() {
    let was = map(&[("endpoint", "https://nas.test")]);
    let saved = || map(&[("username", "me"), ("password", "old")]);
    let options = [("endpoint", "https://other.test")];
    for secrets in [&[][..], &[("username", "me")][..]] {
        let asked = request("webdav", &options, secrets);
        assert!(kept_secrets(saved(), &was, &asked).is_err());
    }
    let all = [("username", "you"), ("password", "theirs")];
    let asked = request("webdav", &options, &all);
    assert_eq!(kept_secrets(saved(), &was, &asked).unwrap(), map(&all));
}

#[test]
fn sftp_keeps_only_the_secret_it_signs_in_with() {
    let was = map(&[("endpoint", "nas.test"), ("user", "me")]);
    let asked = request(
        "sftp",
        &[
            ("endpoint", "nas.test"),
            ("user", "me"),
            ("key", "/keys/id"),
        ],
        &[("passphrase", "open")],
    );
    let kept = kept_secrets(map(&[("password", "old")]), &was, &asked).unwrap();
    assert_eq!(kept, map(&[("passphrase", "open")]));
    let asked = request("sftp", &[("endpoint", "nas.test")], &[("password", "new")]);
    let kept = kept_secrets(map(&[("passphrase", "old")]), &was, &asked).unwrap();
    assert_eq!(kept, map(&[("password", "new")]));
}

#[test]
fn a_changed_place_keeps_its_id_and_forgets_only_what_is_elsewhere() {
    let place = far_place("Changing", "http://127.0.0.1:1/changing");
    let other = far_place("Taken already", "http://127.0.0.1:1/taken");
    let store = indexed(&place, &[("trip/a.jpg", 3, None)]);
    let origin = |account: &str, endpoint: &str| Origin::Cloud {
        service: "webdav".into(),
        account: account.into(),
        root: String::new(),
        options: map(&[("endpoint", endpoint)]),
    };
    // Another user at the same address sees the same files.
    let now = origin("someone", "http://127.0.0.1:1/changing");
    assert!(!leads_elsewhere(&place.origin, &now));
    opened()
        .set_origin(&place.id, "Renamed", &now, false)
        .unwrap();
    assert!(store.get("trip/a.jpg").unwrap().is_some());

    let now = origin("someone", "http://127.0.0.1:1/new");
    assert!(leads_elsewhere(&place.origin, &now));
    opened()
        .set_origin(&place.id, "Renamed", &now, true)
        .unwrap();
    assert!(store.get("trip/a.jpg").unwrap().is_none());
    let source = opened().source(&place.id).unwrap();
    assert_eq!(source.name, "Renamed");
    assert_eq!(source.origin, now);

    // Two places never lead to one account.
    assert!(opened()
        .set_origin(&place.id, "Renamed", &other.origin, true)
        .is_err());
    assert_eq!(opened().source(&place.id).unwrap().origin, now);
}
