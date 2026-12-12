use super::super::fake_tests::{info, notice, rows, Fake};
use super::*;

fn market(name: &str, path: Option<&str>, plugins: Value) -> Value {
    let mut market = json!({ "name": name, "plugins": plugins });
    if let Some(path) = path {
        market["path"] = json!(path);
    }
    market
}

#[tokio::test(flavor = "multi_thread")]
async fn apps_list_what_is_installed_and_whether_it_runs() {
    let fake = Fake::new();
    fake.answer(
        "app/installed",
        json!({ "apps": [
            { "runtimeName": "Figma", "enabled": true, "callable": true },
            { "id": "linear", "enabled": false },
            { "id": "notion", "callable": false },
            {}
        ]}),
    );
    let (title, sections) = info(run(fake.context(Some("t-1"), ""), "apps").await.unwrap());
    assert_eq!(title, "Apps");
    assert_eq!(
        rows(&sections[0]),
        [
            ("Figma".to_string(), "on".to_string()),
            ("linear".to_string(), "off".to_string()),
            ("notion".to_string(), "on, not callable".to_string()),
            ("app".to_string(), "on".to_string()),
        ]
    );
    assert!(fake.requests().contains(r#""threadId":"t-1""#));
    fake.answer("app/installed", json!({}));
    let (_, sections) = info(run(fake.context(None, ""), "apps").await.unwrap());
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .starts_with("No apps are installed."));
    fake.refuse("app/installed", "not signed in");
    assert!(run(fake.context(None, ""), "apps").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn plugins_list_local_marketplaces_then_remote_installs() {
    let fake = Fake::new();
    fake.answer(
        "plugin/list",
        json!({
            "marketplaces": [market("local", Some("/m"), json!([
                { "id": "fmt@local", "name": "fmt", "installed": true, "enabled": false,
                  "interface": { "shortDescription": "Formats code" } },
                { "id": "lint@local", "name": "lint" }
            ]))],
            "marketplaceLoadErrors": [{ "message": "bad.json is broken" }]
        }),
    );
    fake.answer(
        "plugin/installed",
        json!({ "marketplaces": [
            market("local", None, json!([{ "id": "dup" }])),
            { "name": "openai", "interface": { "displayName": "OpenAI" },
              "plugins": [{ "id": "docs@openai", "installed": true }] },
            market("empty", None, json!([]))
        ]}),
    );
    let (title, sections) = info(run(fake.context(None, ""), "plugins").await.unwrap());
    assert_eq!(title, "Plugins");
    assert_eq!(sections[0].heading.as_deref(), Some("local"));
    assert_eq!(
        rows(&sections[0]),
        [
            (
                "fmt@local".to_string(),
                "installed, off · Formats code".to_string()
            ),
            ("lint@local".to_string(), "available".to_string()),
        ]
    );
    assert_eq!(sections[1].heading.as_deref(), Some("OpenAI"));
    assert!(sections[2]
        .text
        .as_deref()
        .unwrap()
        .contains("bad.json is broken"));
    assert!(fake.requests().contains(r#""marketplaceKinds":["local"]"#));
    assert!(fake.requests().contains(r#""cwds":["#));

    fake.answer("plugin/list", json!({}));
    fake.answer("plugin/installed", json!({}));
    assert_eq!(
        notice(run(fake.context(None, ""), "plugins").await.unwrap()),
        "Codex found no plugins."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_is_found_locally_installed_or_in_the_catalog() {
    let fake = Fake::new();
    fake.answer(
        "plugin/list",
        json!({ "marketplaces": [market("local", Some("/m"), json!([
            { "id": "fmt@local", "name": "fmt", "installed": true,
              "interface": { "displayName": "Formatter" } }
        ]))]}),
    );
    fake.answer(
        "plugin/read",
        json!({ "plugin": { "marketplaceName": "local", "description": "Keeps code tidy.",
            "skills": ["format", { "name": "check" }], "mcpServers": [], "hooks": [{ "eventName": "Stop" }] } }),
    );
    let (title, sections) = info(run(fake.context(None, "fmt"), "plugins").await.unwrap());
    assert_eq!(title, "Formatter");
    assert_eq!(sections[0].text.as_deref(), Some("Keeps code tidy."));
    let listed = rows(&sections[0]);
    assert!(listed.contains(&("Installed".to_string(), "yes".to_string())));
    assert!(listed.contains(&("Skills".to_string(), "format, check".to_string())));
    assert!(listed.contains(&("Hooks".to_string(), "Stop".to_string())));
    assert!(fake.requests().contains(r#""marketplacePath":"/m""#));

    fake.answer(
        "plugin/search",
        json!({ "data": [
            { "marketplaceName": "openai", "plugin": { "id": "web-tools@openai", "name": "web-tools" } },
            { "marketplaceName": "openai", "plugin": { "id": "x@openai", "name": "x" } }
        ]}),
    );
    fake.answer(
        "plugin/install",
        json!({ "appsNeedingAuth": [
            { "name": "Slack", "installUrl": "https://slack.example/auth" }, { "name": "Drive" }, {}
        ]}),
    );
    let (title, sections) = info(
        run(fake.context(None, "install web-tools"), "plugins")
            .await
            .unwrap(),
    );
    assert_eq!(title, "Installed web-tools@openai");
    let text = sections[0].text.clone().unwrap();
    assert!(text.contains("[Slack](https://slack.example/auth)") && text.contains("- Drive"));
    assert!(fake.requests().contains(r#""searchTerm":"web tools""#));
    assert!(fake
        .requests()
        .contains(r#""remoteMarketplaceName":"openai""#));

    fake.answer("plugin/install", json!({}));
    assert_eq!(
        notice(
            run(fake.context(None, "install fmt@local"), "plugins")
                .await
                .unwrap()
        ),
        "Installed fmt@local."
    );
    let missing = run(fake.context(None, "nothing@nowhere"), "plugins")
        .await
        .unwrap_err();
    assert_eq!(
        missing,
        "Codex has no plugin nothing@nowhere. See /plugins."
    );
    let bare = run(fake.context(None, "install"), "plugins")
        .await
        .unwrap_err();
    assert!(bare.starts_with("Write the plugin after the command"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_named_twice_must_say_its_marketplace() {
    let fake = Fake::new();
    fake.answer(
        "plugin/list",
        json!({ "marketplaces": [
            market("a", Some("/a"), json!([{ "name": "fmt", "id": "fmt@a" }])),
            market("b", Some("/b"), json!([{ "name": "fmt", "id": "fmt@b" }]))
        ]}),
    );
    let error = run(fake.context(None, "fmt"), "plugins").await.unwrap_err();
    assert!(
        error.contains("More than one marketplace has fmt"),
        "{error}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_plugin_finds_its_id_first() {
    let fake = Fake::new();
    fake.answer(
        "plugin/installed",
        json!({ "marketplaces": [market("local", None, json!([{ "name": "fmt", "id": "fmt@local" }]))]}),
    );
    assert_eq!(
        notice(
            run(fake.context(None, "uninstall fmt"), "plugins")
                .await
                .unwrap()
        ),
        "Removed fmt@local."
    );
    assert!(fake.requests().contains(r#""pluginId":"fmt@local""#));
    assert_eq!(
        notice(
            run(fake.context(None, "uninstall x@y"), "plugins")
                .await
                .unwrap()
        ),
        "Removed x@y."
    );
    let error = run(fake.context(None, "uninstall other"), "plugins")
        .await
        .unwrap_err();
    assert_eq!(error, "No plugin called other is installed. See /plugins.");
    fake.refuse("plugin/uninstall", "busy");
    assert!(run(fake.context(None, "uninstall x@y"), "plugins")
        .await
        .is_err());
}
