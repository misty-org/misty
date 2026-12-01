use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use sources::{
    bytes::{self, ByteProvider},
    peer::{self, Node, Peer, PeerProvider},
    store::{self, Seen},
    sync, Origin, Source, SourceKind, Sources,
};

fn loopback(node: &Node) -> Vec<String> {
    node.bound()
        .into_iter()
        .filter(|addr| addr.is_ipv4())
        .map(|addr| SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), addr.port()).to_string())
        .collect()
}

fn peer(device: &str, node: &Node) -> Peer {
    Peer {
        device: device.into(),
        name: device.to_uppercase(),
        endpoint: node.address().0,
        addrs: loopback(node),
        online: true,
    }
}

fn on_computer(sources: &Sources, shared: &Source, root: &str) -> Source {
    sources
        .add(
            SourceKind::Computer,
            &format!("Shared {root}"),
            Origin::Computer {
                device: "b".into(),
                device_name: "B".into(),
                source: shared.id.0.clone(),
                root: root.into(),
            },
            false,
        )
        .unwrap()
}

fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[tokio::test(flavor = "multi_thread")]
async fn another_computer_reads_a_shared_place_and_changes_it_only_once_allowed() {
    let root = tempfile::Builder::new()
        .prefix("misty-peer-writes-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(root.path()).unwrap();
    let place = root.join("place");
    std::fs::create_dir_all(place.join("Sub/deep")).unwrap();
    file(&place, "hello.txt", b"hello from b");
    file(&place.join("Sub"), "inner.txt", b"inner");
    let outside = root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let trash = root.join("trash");
    std::fs::create_dir_all(&trash).unwrap();
    let trashed = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
    let seen = trashed.clone();
    let holding = trash.clone();
    sync::set_local_trash(move |path: &Path| {
        std::fs::rename(path, holding.join(path.file_name().unwrap()))
            .map_err(|e| e.to_string())?;
        seen.lock().unwrap().push(path.to_path_buf());
        Ok(())
    });

    let sources = Sources::open(&root.join("data")).unwrap();
    let shared = sources
        .add(
            SourceKind::Folder,
            "Place",
            Origin::Local {
                path: place.clone(),
                volume: None,
            },
            false,
        )
        .unwrap();
    sources.set_shared(&shared.id, true).unwrap();

    assert!(peer::shared_sources("b").await.is_err());
    let a = Node::bind([21; 32], None, false).await.unwrap();
    let b = Node::bind([22; 32], None, false).await.unwrap();
    assert!(peer::start_with(a.clone()));
    assert!(!peer::start_with(b.clone()));
    peer::set_peers(vec![peer("b", &b)]);
    b.set_peers(vec![peer("a", &a)]);
    assert_eq!(peer::peers().len(), 1);
    assert_eq!(peer::address().unwrap().0, a.address().0);

    let listed = peer::shared_sources("b").await.unwrap();
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].writable);

    let remote = on_computer(sources, &shared, "");
    let provider = PeerProvider::for_source(&remote).unwrap();
    let names: Vec<String> = provider
        .list("")
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.name)
        .collect();
    assert!(names.contains(&"hello.txt".to_owned()) && names.contains(&"Sub".to_owned()));
    let stat = provider.stat("hello.txt").await.unwrap();
    assert_eq!((stat.size, stat.folder), (12, false));
    assert_eq!(
        provider.read_range("hello.txt", 6, 4).await.unwrap(),
        b"from"
    );
    let cached = bytes::provider_for(&remote, &root.join("cache")).unwrap();
    assert_eq!(
        cached.read_range("hello.txt", 0, 5).await.unwrap(),
        b"hello"
    );
    assert_eq!(
        cached.read_range("hello.txt", 0, 5).await.unwrap(),
        b"hello"
    );
    assert!(bytes::direct_provider_for(&remote).is_ok());

    let sub = on_computer(sources, &shared, "/Sub/");
    let inside = PeerProvider::for_source(&sub).unwrap();
    let names: Vec<String> = inside
        .list("")
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.path)
        .collect();
    assert!(names.contains(&"inner.txt".to_owned()));
    assert_eq!(inside.stat("inner.txt").await.unwrap().path, "inner.txt");

    assert!(provider.list("../").await.is_err());
    assert!(provider.read_range("/etc/hosts", 0, 10).await.is_err());
    let refused = provider
        .make_folder("", "New")
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("isn't turned on"), "{refused}");
    let upload = file(&outside, "up.txt", b"uploaded");
    assert!(provider.put_file("", &upload).await.is_err());

    sources.set_peer_writes(&shared.id, true).unwrap();
    assert!(peer::shared_sources("b").await.unwrap()[0].writable);
    assert_eq!(provider.make_folder("", "New").await.unwrap(), "New");
    assert!(place.join("New").is_dir());
    assert_eq!(provider.make_folder("", "New").await.unwrap(), "New");
    assert!(provider.make_folder("", "../escape").await.is_err());
    assert!(provider.make_folder("", "..").await.is_err());
    let landed = provider.put_file("New", &upload).await.unwrap();
    assert_eq!(landed, "New/up.txt");
    assert_eq!(
        std::fs::read(place.join("New/up.txt")).unwrap(),
        b"uploaded"
    );
    let again = provider.put_file("New", &upload).await.unwrap();
    assert_ne!(again, landed);
    assert_eq!(
        std::fs::read(place.join("New/up.txt")).unwrap(),
        b"uploaded"
    );
    assert!(provider.rename("New/up.txt", "a/b").await.is_err());
    let again_name = store::name_of(&again).to_owned();
    assert!(provider.rename("New/up.txt", &again_name).await.is_err());
    assert_eq!(
        provider.rename("New/up.txt", "renamed.txt").await.unwrap(),
        "New/renamed.txt"
    );
    assert!(provider.move_to("New/renamed.txt", "../").await.is_err());
    assert_eq!(
        provider.move_to("New/renamed.txt", "").await.unwrap(),
        "renamed.txt"
    );
    assert!(provider.move_to(&again, "").await.is_ok());
    assert!(provider.move_to("hello.txt", "Sub").await.is_ok());
    assert!(place.join("Sub/hello.txt").exists());
    file(&place, "hello.txt", b"hello from b");
    assert!(provider.move_to("hello.txt", "Sub").await.is_err());
    provider.trash(&["renamed.txt".to_owned()]).await.unwrap();
    assert!(!place.join("renamed.txt").exists());
    assert!(trash.join("renamed.txt").exists());
    assert!(trashed.lock().unwrap()[0].ends_with("renamed.txt"));
    assert!(provider.trash(&["../x".to_owned()]).await.is_err());
    assert_eq!(
        inside.make_folder("deep", "made").await.unwrap(),
        "deep/made"
    );
    assert!(place.join("Sub/deep/made").is_dir());

    let store = sources.store(&shared.id).unwrap();
    let walk = store.begin_walk().unwrap();
    let rows = |path: &str, kind: i64| Seen {
        path: path.into(),
        kind,
        size: 5,
        modified: 1,
        inode: None,
    };
    store
        .put(
            walk,
            &[
                rows("Sub", store::FOLDER),
                rows("Sub/inner.txt", store::FILE),
                rows("top.txt", store::FILE),
            ],
        )
        .unwrap();
    let mut walked: Vec<String> = provider
        .walk()
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.path)
        .collect();
    walked.sort();
    assert_eq!(walked, vec!["Sub", "Sub/inner.txt", "top.txt"]);
    let walked: Vec<String> = inside
        .walk()
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.path)
        .collect();
    assert_eq!(walked, vec!["inner.txt"]);

    let send = file(&outside, "sent.txt", b"for you");
    assert!(peer::send_to_computer("b", "a", "", &send).await.is_err());
    let inbox = root.join("inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let received = Arc::new(Mutex::new(Vec::<(String, PathBuf)>::new()));
    let noted = received.clone();
    peer::set_inbox(inbox.clone(), move |from, path| {
        noted
            .lock()
            .unwrap()
            .push((from.to_owned(), path.to_path_buf()));
    });
    let landed = peer::send_to_computer("b", "a", "From A", &send)
        .await
        .unwrap();
    assert_eq!(landed, "From A/sent.txt");
    assert_eq!(
        std::fs::read(inbox.join("From A/sent.txt")).unwrap(),
        b"for you"
    );
    assert_eq!(received.lock().unwrap()[0].0, "a");
    assert!(peer::send_to_computer("b", "a", "../up", &send)
        .await
        .is_err());
    assert!(peer::send_to_computer("nobody", "a", "", &send)
        .await
        .is_err());
    assert!(
        peer::send_file("b", &shared.id.0, "", &outside.join("missing.txt"))
            .await
            .is_err()
    );

    let stranger = Node::bind([23; 32], None, false).await.unwrap();
    stranger.set_peers(vec![peer("b", &b)]);
    assert!(stranger
        .read("b", &shared.id.0, "hello.txt", 0, 5)
        .await
        .is_err());
    assert!(a.read("z", &shared.id.0, "hello.txt", 0, 5).await.is_err());

    let hello = peer::hello_message("device-a", "Studio", "macos").unwrap();
    assert_eq!(hello["type"], "device.hello");
    assert_eq!(hello["endpoint_id"], a.address().0);
}

#[test]
fn the_server_names_the_account_s_other_computers_and_its_relay() {
    let message = serde_json::json!({
        "devices": [
            { "id": "MINE", "name": "This", "endpoint_id": "e0" },
            { "id": "laptop", "name": "Laptop", "endpoint_id": "e1", "addrs": ["10.0.0.2:1", 4], "online": true },
            { "device_id": "nas", "endpoint_id": "e2" },
            { "name": "no id" }
        ],
        "iroh_relay_url": "https://relay.example.test"
    });
    let found = peer::peers_of(&message, "mine");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].device, "laptop");
    assert_eq!(found[0].addrs, vec!["10.0.0.2:1".to_owned()]);
    assert!(found[0].online);
    assert_eq!(
        (found[1].device.as_str(), found[1].name.as_str()),
        ("nas", "")
    );
    assert!(!found[1].online);
    assert_eq!(
        peer::relay_of(&message).as_deref(),
        Some("https://relay.example.test")
    );
    assert_eq!(
        peer::relay_of(&serde_json::json!({ "relay_url": " " })),
        None
    );
    assert_eq!(
        peer::relay_of(&serde_json::json!({ "relay_url": "https://r.test" })).as_deref(),
        Some("https://r.test")
    );
    assert!(peer::peers_of(&serde_json::json!({ "peers": [] }), "x").is_empty());
    assert!(peer::peers_of(&serde_json::json!({}), "x").is_empty());
    let local = Source {
        id: sources::SourceId("x".into()),
        kind: SourceKind::Folder,
        name: "x".into(),
        origin: Origin::Local {
            path: PathBuf::from("/x"),
            volume: None,
        },
        contents: false,
        versions: false,
        peer_writes: false,
        shared: false,
        availability: sources::Availability::Live,
        created_at: 0,
        indexed_at: None,
        records: 0,
        bytes: 0,
    };
    assert!(PeerProvider::for_source(&local).is_err());
    assert!(peer::provider(&local).is_err());
}
