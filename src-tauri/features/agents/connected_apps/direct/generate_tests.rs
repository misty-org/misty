use super::*;

fn entry(name: &str, url: &str, icon: &str) -> Entry {
    Entry {
        name: name.into(),
        description: String::new(),
        url: url.into(),
        icon: icon.into(),
    }
}

#[test]
fn a_page_s_icons_are_ranked_vector_first_then_by_size() {
    let base = url::Url::parse("https://acme.com/app/").unwrap();
    let html = r#"<link rel="icon" href="/small.png" sizes="16x16"><link rel="apple-touch-icon" href="touch.png"><link rel="icon" href="/logo.svg"><link rel="icon" href="/big.png" sizes="256x256"><link rel="icon" href="data:image/png;base64,AA"><link rel="icon" href="http://acme.com/plain.png"><link rel="stylesheet" href="/s.css"><link rel="icon"><link rel='shortcut icon' href='/fav.ico'>"#;
    assert_eq!(
        page_icons(html, &base),
        vec![
            "https://acme.com/logo.svg",
            "https://acme.com/big.png",
            "https://acme.com/app/touch.png",
            "https://acme.com/small.png",
            "https://acme.com/fav.ico",
        ]
    );
    assert!(page_icons("<html></html>", &base).is_empty());
}

#[test]
fn a_home_is_the_registrable_domain_of_an_address() {
    assert_eq!(
        home_of("https://mcp.acme.com/mcp").unwrap().as_str(),
        "https://acme.com/"
    );
    assert_eq!(
        home_of("https://api.mcp.acme.co.uk/x").unwrap().as_str(),
        "https://acme.co.uk/"
    );
    assert_eq!(
        home_of("https://localhost:8080/").unwrap().as_str(),
        "https://localhost/"
    );
    assert!(home_of("not a url").is_none());
    assert_eq!(domain_of("https://a.b.example.org/x"), "example.org");
    assert_eq!(domain_of("nothing"), "");
}

#[test]
fn names_starting_with_a_letter_sort_first_ignoring_case() {
    assert_eq!(sort_key(" Zed "), (false, "zed".to_owned()));
    assert_eq!(sort_key("3d tools"), (true, "3d tools".to_owned()));
    assert!(sort_key("apple") < sort_key("Banana"));
    assert!(sort_key("zebra") < sort_key("1password"));
}

#[test]
fn tidying_keeps_the_makers_first_and_drops_crowded_domains() {
    let mut entries = vec![
        entry("zeta", "https://zeta.example/mcp", ""),
        entry(
            "Alpha",
            "https://alpha.example/mcp",
            "https://alpha.example/i.png",
        ),
        entry("Linear", "https://mcp.linear.app/mcp", ""),
        entry("Notion", "https://mcp.notion.com/mcp", ""),
        entry(
            "beta",
            "https://beta.example/mcp",
            "https://beta.example/i.png",
        ),
    ];
    for index in 0..6 {
        entry_into(&mut entries, index);
    }
    let names: Vec<String> = tidy(entries).into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["Notion", "Linear", "Alpha", "beta", "zeta"]);
}

fn entry_into(entries: &mut Vec<Entry>, index: usize) {
    entries.push(entry(
        &format!("crowd {index}"),
        &format!("https://s{index}.crowd.example/mcp"),
        "",
    ));
}
