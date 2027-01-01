#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use misty_cef::bot_click_lock::{BotInteractionKind, ClickTarget};
use misty_cef::bot_network_lock::{BotBrowseMode, BotOriginScope};

use super::*;

const SITE: &str = "https://campus.example.edu";

fn site(origin: &str, click_allowed: bool) -> BotSite {
    BotSite {
        origin: origin.to_owned(),
        click_allowed,
    }
}

fn step(job: &str, action: &str, arguments: Value) -> Step {
    Step {
        account: "acct_1".to_owned(),
        bot_id: "study_bot".to_owned(),
        job_id: job.to_owned(),
        action: action.to_owned(),
        arguments,
        sites: vec![site(SITE, false)],
        open_web: false,
        folder: PathBuf::from("/nowhere"),
    }
}

fn page(step: &Step, open_web: bool) -> BotPage {
    BotPage {
        account: step.account.clone(),
        job: step.job(),
        site: if open_web {
            String::new()
        } else {
            SITE.to_owned()
        },
        open_web,
        searches: false,
        window: "window-1".to_owned(),
        shown: false,
        used: tick(),
        clicked: None,
    }
}

fn url(address: &str) -> Url {
    Url::parse(address).unwrap()
}

#[test]
fn every_step_is_refused_while_the_owner_has_the_pages() {
    let mut step = step("job_paused", "read", json!({}));
    step.bot_id = "paused_bot".to_owned();
    assert!(refuse_while_taken(&step).is_ok());
    bot_browser::note_paused("acct_1", "paused_bot", true);
    assert_eq!(refuse_while_taken(&step), Err(TAKEN_OVER.to_owned()));
    // Only that Bot waits.
    let other = self::step("job_paused", "read", json!({}));
    assert!(refuse_while_taken(&other).is_ok());
    bot_browser::note_paused("acct_1", "paused_bot", false);
    assert!(refuse_while_taken(&step).is_ok());
}

#[test]
fn a_page_answers_only_to_the_job_that_opened_it() {
    let own = step("job_own", "read", json!({ "tabId": "bot-page-own" }));
    pages()
        .open
        .insert("bot-page-own".to_owned(), page(&own, false));
    assert!(page_of(&own).is_ok());

    let other_job = step("job_other", "read", json!({ "tabId": "bot-page-own" }));
    assert_eq!(page_of(&other_job).unwrap_err(), CLOSED);
    let mut other_account = step("job_own", "read", json!({ "tabId": "bot-page-own" }));
    other_account.account = "acct_2".to_owned();
    assert_eq!(page_of(&other_account).unwrap_err(), CLOSED);
    let unknown = step("job_own", "read", json!({ "tabId": "agent-1" }));
    assert_eq!(page_of(&unknown).unwrap_err(), CLOSED);
    assert!(page_of(&step("job_own", "read", json!({}))).is_err());

    closed("bot-page-own");
    assert_eq!(page_of(&own).unwrap_err(), CLOSED);
}

#[test]
fn the_page_used_last_comes_first() {
    let mut first = step("job_order", "read", json!({ "tabId": "bot-page-a" }));
    first.bot_id = "order_bot".to_owned();
    let page = |step: &Step| self::page(step, false);
    pages().open.insert("bot-page-a".to_owned(), page(&first));
    pages().open.insert("bot-page-b".to_owned(), page(&first));
    assert_eq!(of_bot("acct_1", "order_bot"), ["bot-page-b", "bot-page-a"]);
    page_of(&first).unwrap();
    assert_eq!(of_bot("acct_1", "order_bot"), ["bot-page-a", "bot-page-b"]);
    assert!(of_bot("acct_2", "order_bot").is_empty());
    closed("bot-page-a");
    closed("bot-page-b");
}

#[test]
fn a_page_the_owner_is_on_outlives_its_job_until_it_is_handed_back() {
    let mut owner = step("job_ended", "read", json!({}));
    owner.bot_id = "ended_bot".to_owned();
    pages()
        .open
        .insert("bot-page-c".to_owned(), page(&owner, false));
    pages()
        .open
        .insert("bot-page-d".to_owned(), page(&owner, true));
    pages().jobs.entry(owner.job()).or_default();
    // Nothing closes while the job goes on.
    assert!(take_ended("acct_1", "ended_bot", false).is_empty());

    // It shows only in the window it lies in.
    assert!(!may_show("bot-page-c", "window-2"));
    assert!(may_show("bot-page-c", "window-1"));
    assert!(may_show("agent-1", "window-2"));

    pages().jobs.remove(&owner.job());
    let closed = |held: bool| -> Vec<String> {
        take_ended("acct_1", "ended_bot", held)
            .into_iter()
            .map(|(tab, _)| tab)
            .collect()
    };
    assert_eq!(closed(true), ["bot-page-d"]);
    assert_eq!(closed(false), ["bot-page-c"]);
}

#[test]
fn a_sign_in_page_gives_the_agent_nothing_of_itself() {
    for address in [
        "https://accounts.google.com/v3/signin/identifier?continue=x",
        "https://campus.example.edu/login",
        "https://campus.example.edu/account/2fa/",
    ] {
        assert!(sign_in::by_address(&url(address)), "{address}");
    }
    for address in [
        "https://campus.example.edu/courses?next=/login",
        "https://campus.example.edu/projects/login-form",
        "https://campus.example.edu/",
    ] {
        assert!(!sign_in::by_address(&url(address)), "{address}");
    }

    let step = step("job_sign_in", "read", json!({}));
    let answer = sign_in::describe(
        "bot-page-1",
        &page(&step, false),
        &url("https://campus.example.edu/login?token=secret#also-secret"),
    );
    assert_eq!(answer["needsSignIn"], true);
    assert_eq!(answer["url"], "https://campus.example.edu/login");
    assert!(answer["message"]
        .as_str()
        .unwrap()
        .contains("browser_sign_in"));
    assert!(!answer.to_string().contains("secret"));
    for field in ["text", "tree", "image", "file", "matches"] {
        assert!(answer[field].is_null());
    }
}

#[test]
fn a_bot_opens_its_own_websites_and_others_only_when_allowed() {
    let mut step = step("job_modes", "open", json!({}));
    let (own, other) = (
        url("https://www.campus.example.edu/a"),
        url("https://example.org/"),
    );
    assert_eq!(open::on_open_web(&step, &own), Ok(false));
    assert!(open::on_open_web(&step, &other).is_err());
    // A name that only ends the same way is another website.
    assert!(open::on_open_web(&step, &url("https://notcampus.example.edu/")).is_err());

    step.open_web = true;
    assert_eq!(open::on_open_web(&step, &other), Ok(true));
    step.arguments = json!({ "mode": "my_sites" });
    assert!(open::on_open_web(&step, &other).is_err());
    step.arguments = json!({ "mode": "open_web" });
    assert_eq!(open::on_open_web(&step, &own), Ok(true));
    step.open_web = false;
    assert!(open::on_open_web(&step, &own).is_err());
}

#[test]
fn only_web_addresses_without_a_password_are_opened() {
    assert_eq!(
        open::web_address("campus.example.edu/a").unwrap().as_str(),
        "https://campus.example.edu/a"
    );
    for address in [
        "",
        "file:///etc/passwd",
        "chrome://settings",
        "javascript:alert(1)",
        "https://name:word@campus.example.edu/",
    ] {
        assert!(open::web_address(address).is_err(), "{address}");
    }
}

#[test]
fn a_page_may_load_only_what_the_step_allows() {
    let mut step = step("job_policy", "open", json!({}));
    let looking = open::policy(&step, false, &url(SITE));
    assert_eq!(looking.mode, BotBrowseMode::LookOnly);
    assert!(matches!(
        &looking.scope,
        BotOriginScope::MySites { allowed_hosts, .. }
            if allowed_hosts.len() == 1 && allowed_hosts.contains("campus.example.edu")
    ));

    step.sites = vec![site(SITE, true), site("https://library.example.org", false)];
    let clicking = open::policy(&step, false, &url(SITE));
    assert!(clicking.click_enabled_for_host("campus.example.edu"));
    assert!(!clicking.click_enabled_for_host("library.example.org"));

    // The open web is always look only.
    let open_web = open::policy(&step, true, &url("https://example.org/a"));
    assert_eq!(open_web.mode, BotBrowseMode::LookOnly);
    assert!(matches!(open_web.scope, BotOriginScope::OpenWeb { .. }));
}

#[test]
fn a_click_needs_the_owners_choice_and_a_harmless_target() {
    let target = |text: &str| ClickTarget {
        action: Some(BotInteractionKind::Click),
        tag: "a".to_owned(),
        text: text.to_owned(),
        has_element_identity: true,
        ..ClickTarget::default()
    };
    let mut step = step("job_click", "click", json!({}));
    let here = "https://campus.example.edu/courses";
    let looking = open::policy(&step, false, &url(SITE));
    let refused = act::may_click(&looking, here, &[target("Week 2")]).unwrap_err();
    assert!(refused.contains("only look"));

    step.sites = vec![site(SITE, true)];
    let clicking = open::policy(&step, false, &url(SITE));
    assert_eq!(act::may_click(&clicking, here, &[target("Week 2")]), Ok(()));
    assert!(act::may_click(&clicking, here, &[]).is_err());
    assert!(act::may_click(&clicking, here, &[target("Submit assignment")]).is_err());
    // Everything the click reaches counts, not only the element that was named.
    assert!(act::may_click(&clicking, here, &[target("icon"), target("Delete")]).is_err());
    assert!(act::may_click(&clicking, "https://example.org/", &[target("Week 2")]).is_err());
}

#[test]
fn the_open_web_opens_only_what_the_job_has_seen() {
    let job = ("study_bot".to_owned(), "job_links".to_owned());
    let target = url("https://www.example.org/guide/");
    // A job that never opened a page has seen nothing.
    links::note(&job, ["https://example.org/guide"].into_iter());
    assert!(!links::may_open(&job, &target));

    pages().jobs.entry(job.clone()).or_default();
    links::note(
        &job,
        [
            "http://example.org/guide#part",
            "https://duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.net%2Fpost%3Fid%3D7&rut=x",
        ]
        .into_iter(),
    );
    assert!(links::may_open(&job, &target));
    assert!(links::may_open(&job, &url("https://example.net/post?id=7")));
    assert!(!links::may_open(
        &job,
        &url("https://example.net/post?id=8")
    ));
    assert!(!links::may_open(
        &job,
        &url("https://example.org/guide?stolen=words")
    ));
    assert!(links::may_open(
        &job,
        &url("https://duckduckgo.com/?q=rust")
    ));
    assert!(!links::may_open(
        &job,
        &url("https://duckduckgo.com.example.org/")
    ));
    pages().jobs.remove(&job);
}

#[test]
fn a_pdf_stays_in_the_jobs_folder_and_never_replaces_a_file() {
    for asked in ["../../outside.pdf", "/etc/outside", "a\\..\\outside.pdf"] {
        let name = read::pdf_name(asked, "Title");
        assert_eq!(name, "outside.pdf", "{asked}");
    }
    assert_eq!(read::pdf_name("", "Week 1/2"), "Week 1-2.pdf");
    assert_eq!(read::pdf_name("", ""), "page.pdf");

    let folder = tempfile::tempdir().unwrap();
    let first = read::save_new(folder.path(), "week.pdf", b"one").unwrap();
    let second = read::save_new(folder.path(), "week.pdf", b"two").unwrap();
    assert_ne!(first, second);
    assert_eq!(std::fs::read(&first).unwrap(), b"one");
    assert_eq!(std::fs::read(&second).unwrap(), b"two");

    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("target.pdf");
        std::os::unix::fs::symlink(&target, folder.path().join("linked.pdf")).unwrap();
        let saved = read::save_new(folder.path(), "linked.pdf", b"three").unwrap();
        assert!(saved.starts_with(folder.path().canonicalize().unwrap()));
        assert!(!target.exists());

        std::os::unix::fs::symlink(outside.path(), folder.path().join("downloads")).unwrap();
        assert!(open::own_folder(folder.path(), "downloads").is_err());
    }
    assert!(read::save_new(std::path::Path::new("relative"), "week.pdf", b"x").is_err());
}

#[test]
fn a_long_job_id_still_gets_a_profile_of_its_own() {
    assert_eq!(open::short("job-1"), "job-1");
    let long = format!("queued_{}", "a".repeat(80));
    assert_eq!(open::short(&long).len(), 32);
    assert_ne!(open::short(&long), open::short(&format!("{long}b")));
}

#[test]
fn a_step_reads_what_its_schema_asks_for() {
    use misty_agents::tools::BrowserHostAction as Act;
    let sample = |field: &str, about: &Value| match (field, about["type"].as_str().unwrap()) {
        ("url", "string") => json!("https://shop.example/"),
        ("mode", "string") => about["enum"][0].clone(),
        (_, "string") => json!("words"),
        (_, "integer") => json!(300),
        (_, "boolean") => json!(true),
        (field, other) => panic!("{field} is a {other}, which no step reads"),
    };
    for spec in misty_agents::tools::catalog()
        .iter()
        .filter(|spec| spec.domain == "browser")
    {
        let action = Act::named(spec.action);
        if spec.execution == misty_agents::tools::ActionExecution::Disallowed {
            assert!(action.is_none(), "{} is never carried out", spec.action);
            continue;
        }
        // `page_agent/steps.rs` reads these whole, so a missing field never gets past it.
        if matches!(action, Some(Act::Step(_))) {
            continue;
        }
        let schema = misty_agents::tools::input_schema(spec);
        let whole: serde_json::Map<String, Value> = schema["properties"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(field, about)| (field.clone(), sample(field, about)))
            .collect();
        // The check each kind of step makes of its own input, before it touches a page.
        let read = |arguments: serde_json::Map<String, Value>| -> Result<(), String> {
            let step = step("job", spec.action, Value::Object(arguments));
            let named = |field: &str| match step.text(field) {
                "" => Err(format!("{field} is missing")),
                _ => Ok(()),
            };
            match action.unwrap() {
                Act::Open => open::web_address(step.text("url")).map(drop),
                Act::Search => open::search_words(&step.arguments).map(drop),
                Act::Scroll => named("tabId").and(act::how_far(&step.arguments).map(drop)),
                Act::Wait => {
                    assert_eq!(act::how_long(&step.arguments).as_millis(), 300);
                    named("tabId")
                }
                Act::Find => named("tabId").and(named("query")),
                Act::Click
                | Act::Type
                | Act::Close
                | Act::Read
                | Act::Snapshot
                | Act::Visual
                | Act::Pdf => named("tabId"),
                Act::DownloadsList => Ok(()),
                Act::SignIn => named("url").and(named("why")),
                Act::Step(_) => unreachable!("left out above"),
            }
        };
        let name = spec.action;
        read(whole.clone()).unwrap_or_else(|why| panic!("browser.{name}: {why}"));
        for field in spec.required_fields {
            let mut without = whole.clone();
            without.remove(*field);
            assert!(
                read(without).is_err(),
                "browser.{name} runs without {field}"
            );
        }
    }
}
