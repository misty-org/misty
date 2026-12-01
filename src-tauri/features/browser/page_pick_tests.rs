use super::is_local_page;

fn local(address: &str) -> bool {
    is_local_page(&url::Url::parse(address).unwrap())
}

#[test]
fn a_local_address_is_recognized_however_it_is_written() {
    for address in [
        "http://LOCALHOST:3000/",
        "http://localhost.:5173/",
        "http://admin.app.localhost/",
        "http://[0:0:0:0:0:0:0:1]:8080/",
    ] {
        assert!(local(address), "{address}");
    }
}

#[test]
fn a_public_page_dressed_as_a_local_one_is_refused() {
    for address in [
        "http://localhost@example.com/",
        "http://example.com/?next=http://localhost:3000",
        "http://example.com/#localhost",
        "http://127.0.0.1.nip.io/",
        "http://localhost.attacker.dev/",
        "http://0.0.0.0:3000/",
    ] {
        assert!(!local(address), "{address}");
    }
}
