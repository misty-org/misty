use super::*;

fn step(chat: &str, action: &str, arguments: Value) -> Step {
    Step {
        account: "acct_1".to_owned(),
        chat: chat.to_owned(),
        run_id: format!("run_of_{chat}"),
        action: action.to_owned(),
        arguments,
        folder: PathBuf::from("/nowhere"),
    }
}

fn put(step: &Step, tab: &str, view: &str, url: &str) {
    pages().insert(
        tab.to_owned(),
        ChatPage {
            account: step.account.clone(),
            chat: step.chat.clone(),
            view: view.to_owned(),
            url: url.to_owned(),
            title: String::new(),
            searches: false,
            arriving: false,
            used: tick(),
            clicked: None,
        },
    );
}

fn at(chat: &str, tab: &str) -> Step {
    step(chat, "read", json!({ "tabId": tab }))
}

#[test]
fn a_page_belongs_to_its_chat_and_stays_for_the_next_message() {
    put(
        &at("chat_a", ""),
        "chat-page-a1",
        "agent-a1",
        "https://a.example/one?key=secret",
    );
    // Another answer in the same chat finds it.
    let mut later = at("chat_a", "chat-page-a1");
    later.run_id = "run_later".to_owned();
    assert_eq!(page_of(&later).unwrap().0, "chat-page-a1");
    // No other chat does, nor another account.
    let other = page_of(&at("chat_b", "chat-page-a1")).unwrap_err();
    assert_eq!(other, CLOSED);
    let mut stranger = at("chat_a", "chat-page-a1");
    stranger.account = "acct_2".to_owned();
    assert_eq!(page_of(&stranger).unwrap_err(), CLOSED);
    // A lost ID brings the chat's own pages, without what an address may hide.
    let lost = page_of(&at("chat_a", "chat-page-gone")).unwrap_err();
    assert!(
        lost.contains("chat-page-a1 at https://a.example/one."),
        "{lost}"
    );
    assert!(!lost.contains("secret"));
    assert!(page_of(&at("chat_a", "")).unwrap_err().contains("tabId"));
}

#[test]
fn a_page_sleeps_and_wakes_and_only_the_person_or_the_page_ends_it() {
    let mine = at("chat_c", "chat-page-c1");
    put(&mine, "chat-page-c1", "agent-c1", "https://c.example/");
    let wake = |view: &str| profile_to_wake("chat-page-c1", view);
    assert!(wake("agent-c2").is_err());
    fell_asleep("agent-c1", "https://c.example/next", "Next");
    assert_eq!(page_of(&mine).unwrap().1.url, "https://c.example/next");
    // It wakes in the chat's own profile, and only as an agent's page.
    assert_eq!(wake("agent-c2"), Ok(Some(profile("acct_1", "chat_c"))));
    assert!(wake("person-1").is_err());
    assert!(woken("chat-page-c1", "agent-c2"));
    // Woken from two sides at once, the second one is too late.
    assert!(!woken("chat-page-c1", "agent-c3"));
    // An older view that ends late changes nothing.
    assert_eq!(slept("agent-c1", false), None);
    assert_eq!(page_of(&mine).unwrap().1.view, "agent-c2");
    closed_by_person("agent-c2");
    assert!(page_of(&mine).is_err());
    assert!(wake("agent-c4").is_err());

    put(&mine, "chat-page-c1", "", "https://c.example/");
    closed_by_person("");
    assert!(page_of(&mine).is_ok());
    closed_by_person("chat-page-c1");
    assert!(page_of(&mine).is_err());

    put(&mine, "chat-page-c1", "agent-c5", "https://c.example/");
    assert!(slept("agent-c5", true).is_some());
    assert!(page_of(&mine).is_err());
}

#[test]
fn a_chats_profile_is_its_own_lives_in_memory_and_takes_no_extensions() {
    let one = profile("acct_1", "chat_1");
    assert_eq!(one, profile("acct_1", "chat_1"));
    assert_ne!(one, profile("acct_1", "chat_2"));
    assert_ne!(one, profile("acct_2", "chat_1"));
    assert!(misty_cef::profile::in_memory(&one));
    assert!(misty_cef::profile::is_bot_or_agent(&one));
    assert_eq!(
        misty_cef::profile::ProfileRegistry::validate_id(&one).unwrap(),
        one
    );
    // A page of another kind keeps its own profile.
    assert_eq!(profile_to_wake("browser-1", "agent-1"), Ok(None));
}

#[test]
fn nothing_is_done_while_the_person_has_the_page() {
    let step = step("chat_held", "click", json!({ "tabId": "chat-page-h1" }));
    assert!(refuse_while_taken(&step).is_ok());
    take_over::hold(&step.run_id, true);
    assert_eq!(
        refuse_while_taken(&step),
        Err(take_over::TAKEN_OVER.to_owned())
    );
    take_over::release(&step.run_id);
    assert!(refuse_while_taken(&step).is_ok());
}

#[test]
fn a_sign_in_page_keeps_its_secrets_and_never_asks_for_a_password() {
    let url = Url::parse("https://a.example/login?token=secret#code").unwrap();
    let answer = asks_sign_in("chat-page-s1", &url);
    assert_eq!(answer["url"], "https://a.example/login");
    assert_eq!(answer["needsSignIn"], true);
    assert!(answer["message"]
        .as_str()
        .unwrap()
        .contains("Never ask for a password"));
}

#[test]
fn a_click_says_what_stopped_it() {
    let done = |step: Value| json!({ "ran": 1, "steps": [step] });
    assert_eq!(click::clicked(&done(json!({ "ok": true }))), Ok(()));
    assert_eq!(
        click::clicked(&done(
            json!({ "ok": false, "error": "The person said no." })
        )),
        Err("The person said no.".to_owned())
    );
    let refused =
        json!({ "status": "failure", "tool_error": { "code": "x", "message": "Too late." } });
    assert_eq!(click::clicked(&refused), Err("Too late.".to_owned()));
    assert!(click::clicked(&json!({})).is_err());
}
