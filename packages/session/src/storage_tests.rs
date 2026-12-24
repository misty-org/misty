use super::*;

fn place(service: &str, endpoint: &str) -> Place {
    Place {
        id: "one".into(),
        service: service.into(),
        name: "One".into(),
        account: String::new(),
        root: String::new(),
        options: BTreeMap::from([("endpoint".to_owned(), endpoint.to_owned())]),
    }
}

fn secrets(pairs: &[(&str, &str)]) -> Secrets {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn a_saved_password_never_goes_to_another_address() {
    let was = place("webdav", "https://nas.local:5006/");
    let saved = || secrets(&[("username", "ana"), ("password", "kept")]);
    let same = merged(
        &was,
        saved(),
        &place("webdav", "https://nas.local:5006").options,
        Secrets::new(),
    );
    assert_eq!(same.ok().unwrap()["password"], "kept");
    let other = place("webdav", "https://evil.example").options;
    assert!(merged(&was, saved(), &other, Secrets::new()).is_err());
    let written = secrets(&[("username", "ana"), ("password", "new")]);
    assert_eq!(
        merged(&was, saved(), &other, written).ok().unwrap()["password"],
        "new"
    );
}

#[test]
fn a_new_way_to_sign_in_to_a_server_drops_the_old_one() {
    let was = place("sftp", "nas.local");
    let saved = secrets(&[("password", "old")]);
    let now = merged(
        &was,
        saved,
        &was.options,
        secrets(&[("private_key", "key")]),
    )
    .ok()
    .unwrap();
    assert_eq!(now, secrets(&[("private_key", "key")]));
    let saved = secrets(&[("private_key", "key"), ("passphrase", "phrase")]);
    let now = merged(&was, saved, &was.options, secrets(&[("password", "new")]))
        .ok()
        .unwrap();
    assert_eq!(now, secrets(&[("password", "new")]));
}

#[tokio::test]
async fn an_answer_never_holds_what_signs_in() {
    save(
        place("webdav", "https://nas.local"),
        &secrets(&[("password", "hush")]),
    )
    .ok()
    .unwrap();
    let change = json!({ "ask": "setClients", "clients": { "gdriveClientId": "g", "gdriveClientSecret": "hush" } });
    let clients = told(serde_json::from_value(change).unwrap()).await;
    assert_eq!(clients["result"]["gdriveSecretSaved"], true);
    let places = told(Storage::Places).await;
    assert_eq!(places["result"][0]["name"], "One");
    assert!(!places.to_string().contains("hush") && !clients.to_string().contains("hush"));
    told(Storage::Remove {
        place: "one".into(),
    })
    .await;
    assert!(saved_secrets("one").is_err());
    let gone = told(Storage::List {
        place: "one".into(),
        path: "/".into(),
    })
    .await;
    assert_eq!(gone["code"], "folder");
    forget();
    assert_eq!(
        told(Storage::Clients).await["result"]["gdriveSecretSaved"],
        false
    );
}

#[tokio::test]
async fn work_that_was_given_up_ends_by_itself() {
    let (tell, told) = tokio::sync::oneshot::channel();
    let work = to_the_end(|stopped| async move {
        while going_on(&stopped).is_ok() {
            tokio::task::yield_now().await;
        }
        let _ = tell.send(());
        Ok(())
    });
    let _ = tokio::time::timeout(std::time::Duration::from_millis(20), work).await;
    told.await.unwrap();
}
