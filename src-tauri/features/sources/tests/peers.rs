use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use sources::{
    peer::{Node, Peer},
    Origin, SourceKind, Sources,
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
        name: device.into(),
        endpoint: node.address().0,
        addrs: loopback(node),
        online: true,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_computers_share_only_what_is_shared_and_only_with_each_other() {
    let data = tempfile::tempdir().unwrap();
    let shared_folder = tempfile::tempdir().unwrap();
    let private_folder = tempfile::tempdir().unwrap();
    file_access::fs::write(shared_folder.path().join("hello.txt"), b"hello from a").unwrap();
    file_access::fs::write(private_folder.path().join("secret.txt"), b"not yours").unwrap();
    let sources = Sources::open(data.path()).unwrap();
    let local = |path: &std::path::Path| Origin::Local {
        path: path.to_path_buf(),
        volume: None,
    };
    let shared = sources
        .add(
            SourceKind::Folder,
            "Shared",
            local(shared_folder.path()),
            false,
        )
        .unwrap();
    sources.set_shared(&shared.id, true).unwrap();
    let private = sources
        .add(
            SourceKind::Folder,
            "Private",
            local(private_folder.path()),
            false,
        )
        .unwrap();

    let a = Node::bind([1; 32], None, false).await.unwrap();
    let b = Node::bind([2; 32], None, false).await.unwrap();
    let stranger = Node::bind([3; 32], None, false).await.unwrap();
    a.set_peers(vec![peer("b", &b)]);
    b.set_peers(vec![peer("a", &a)]);
    stranger.set_peers(vec![peer("a", &a)]);

    let listed = b.shared_sources("a").await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, shared.id.0);

    let bytes = b
        .read("a", &shared.id.0, "hello.txt", 0, 100)
        .await
        .unwrap();
    assert_eq!(bytes, b"hello from a");
    let part = b.read("a", &shared.id.0, "hello.txt", 6, 4).await.unwrap();
    assert_eq!(part, b"from");

    assert!(b
        .read("a", &private.id.0, "secret.txt", 0, 100)
        .await
        .is_err());
    assert!(b
        .read("a", &shared.id.0, "../secret.txt", 0, 100)
        .await
        .is_err());
    assert!(stranger.shared_sources("a").await.is_err());
}
