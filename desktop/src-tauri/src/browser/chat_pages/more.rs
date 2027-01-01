//! What a chat's agent does with its pages beyond reading and clicking: moving through their history, showing them,
//! files, and the tools a developer has.
//!
//! The owner may have signed in on a page and handed it back. So on every page that this computer doesn't serve,
//! values that could be a sign-in are named but not given, and what would act as the owner is asked about first.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use misty_agents::tools::PageStep;
use misty_cef::downloads::DownloadState;
use misty_cef::CefBrowserManager;
use misty_core::files::{fs, secrets};
use serde_json::{json, Value};
use tauri::AppHandle;

use super::{about, check, click, mine, open, page_of, pages, ready, seen, sign_in, with, Step};
use crate::agents::run_control::tool_policy::RunFacts;
use crate::agents::run_control::windows::emit_to_own;
use crate::browser::agent_pages::action_confirm::OTHER_KIND;
use crate::browser::agent_pages::page::{
    dialogs,
    record::{self, served_here},
    rules::{self, Rule},
    AgentPage,
};
use crate::browser::agent_pages::page_agent::act::{acting_run, agree_to};
use crate::browser::agent_pages::page_agent::{call, steps};
use crate::browser::bot_pages::act::{self, Touch};

/// Asks the strip of tabs, the Browser page or the floating picture to show a page.
const SHOW: &str = "misty://agent-page-show";
const MOST_RESULT: usize = 40_000;

pub(super) async fn run(app: &AppHandle, step: &Step, action: PageStep) -> Result<Value, String> {
    use PageStep as P;
    match action {
        P::Pages if step.arguments["mine"] == true => mine::list(app, step),
        P::Pages => Ok(list(step)),
        P::Show => show(app, step).await,
        P::Goto => open::open(app, step).await,
        P::Back | P::Forward | P::Reload => open::again(app, step, action).await,
        P::Upload => upload(app, step).await,
        P::Download => download(app, step).await,
        P::Dialog => dialog(app, step).await,
        P::Console | P::Network => recorded(app, step, action).await,
        P::Intercept => intercept(app, step).await,
        P::Cookies => cookies(app, step).await,
        P::Storage => storage(app, step).await,
        P::Emulate => emulate(app, step).await,
        P::Eval => eval(app, step).await,
        P::Get | P::Is | P::ScrollTo | P::Highlight => {
            let (tab, view) = match ready(app, step).await? {
                (tab, Ok(view)) => (tab, view),
                (_, Err(answer)) => return Ok(answer),
            };
            let before = about(&tab, &view);
            let found = steps::look(&view, action, &step.arguments).await?;
            seen(step, &tab, &view, &before, found).await
        }
        P::DoubleClick
        | P::RightClick
        | P::Hover
        | P::Focus
        | P::Check
        | P::Uncheck
        | P::Select
        | P::Clear
        | P::SelectAll
        | P::Press
        | P::InsertText
        | P::Drag
        | P::Mouse => click::touch(app, step, Touch::Step(action)).await,
    }
}

/// This chat's pages, the one used last first.
fn list(step: &Step) -> Value {
    let pages = pages();
    let mut own: Vec<_> = pages.iter().filter(|(_, page)| step.owns(page)).collect();
    own.sort_by_key(|(_, page)| std::cmp::Reverse(page.used));
    let rows: Vec<Value> = own
        .into_iter()
        .map(|(tab, page)| {
            let url = url::Url::parse(&page.url)
                .map(|url| sign_in::clean(&url).to_string())
                .unwrap_or_default();
            json!({ "tabId": tab, "url": url, "title": page.title, "asleep": page.view.is_empty() })
        })
        .collect();
    json!({ "pages": rows })
}

async fn show(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (tab, _) = page_of(step)?;
    let view = open::awake(app, step, &tab).await?;
    let place = match step.text("place") {
        "" => "chat",
        place @ ("chat" | "browser" | "float") => place,
        _ => return Err("Say where with place: chat, browser or float.".to_owned()),
    };
    shown_at(app, step, &tab, &view, place);
    Ok(json!({ "tabId": tab, "shown": place }))
}

/// Shows a page to the owner somewhere.
pub(super) fn shown_at(app: &AppHandle, step: &Step, tab: &str, view: &AgentPage, place: &str) {
    let url = view.url().map(|url| url.to_string()).unwrap_or_default();
    let what = json!({
        "tabId": tab,
        "viewId": view.id(),
        "conversationId": step.chat,
        "runId": step.run_id,
        "url": url,
        "place": place,
    });
    emit_to_own(app, &step.account, SHOW, what);
}

fn is_local(view: &AgentPage) -> bool {
    view.url().is_ok_and(|url| served_here(url.as_str()))
}

/// Asks the owner about a step that would act as them on a website. A page of this computer's own needs no yes.
async fn agree(view: &AgentPage, facts: &RunFacts, kind: &str, what: &str) -> Result<(), String> {
    if is_local(view) {
        return Ok(());
    }
    let before = view.url()?;
    agree_to(view, facts, kind, what).await?;
    if view.url()? != before {
        return Err("The page changed before this step. Look at it again.".to_owned());
    }
    Ok(())
}

/// Finds a file an agent names, which has to lie in the chat's own folder.
fn own_file(folder: &Path, named: &str) -> Result<PathBuf, String> {
    let outside =
        || format!("{named} isn't a file in this chat's folder, so it can't be uploaded.");
    let folder = fs::canonicalize(folder).map_err(|_| outside())?;
    let file = fs::canonicalize(folder.join(named)).map_err(|_| outside())?;
    let inside = file.strip_prefix(&folder).map_err(|_| outside())?;
    if !file.is_file() {
        return Err(outside());
    }
    let secret = inside.components().any(|part| {
        let name = part.as_os_str().to_string_lossy();
        secrets::is_secret_file(&name) || secrets::is_secret_folder(&name)
    });
    if secret {
        return Err(format!(
            "{named} holds secrets, so it stays on this computer."
        ));
    }
    Ok(file)
}

async fn upload(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let facts = acting_run(app, &step.run_id, &step.account).await?;
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let files = step.arguments["paths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|path| own_file(&step.folder, path))
        .collect::<Result<Vec<_>, _>>()?;
    if files.is_empty() {
        return Err("Say which files with paths.".to_owned());
    }
    let asked = json!({
        "selector": step.arguments["selector"], "label": step.arguments["label"],
    });
    let field = call(&view, "prepareUpload", asked.clone()).await?;
    if files.len() > 1 && field["multiple"] != true {
        return Err("This field takes one file at a time.".to_owned());
    }
    let names: Vec<String> = files
        .iter()
        .filter_map(|file| file.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    agree(
        &view,
        &facts,
        "send",
        &format!("upload of {}", names.join(", ")),
    )
    .await?;
    // The same field still, which the script keeps until the files are in it.
    if call(&view, "prepareUpload", asked).await?["name"] != field["name"] {
        return Err("The page changed before this step. Look at it again.".to_owned());
    }
    super::refuse_while_taken(step)?;
    let paths: Vec<String> = files
        .iter()
        .map(|file| file.to_string_lossy().into_owned())
        .collect();
    view.put_files(&paths).await?;
    let done = json!({ "uploaded": names, "field": field["name"] });
    after(step, &tab, &view, done).await
}

/// Answers a step that changed something, unless the page asks for a sign-in now.
async fn after(step: &Step, tab: &str, view: &AgentPage, done: Value) -> Result<Value, String> {
    if let Some(answer) = check(step, tab, view).await? {
        return Ok(answer);
    }
    Ok(with(about(tab, view), done))
}

async fn download(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let begun = chrono::Utc::now();
    let clicked = click::touch(app, step, Touch::Click).await?;
    if clicked["needsSignIn"] == true {
        return Ok(clicked);
    }
    let (_, page) = page_of(step)?;
    let (started, most) = (Instant::now(), act::how_long(&step.arguments));
    loop {
        let file = CefBrowserManager::global()
            .map(|chromium| chromium.downloads.list())
            .unwrap_or_default()
            .into_iter()
            .find(|file| file.tab_id == page.view && file.started_at >= begun);
        let waited = started.elapsed() >= most;
        match file {
            Some(file) if file.state == DownloadState::Completed || waited => {
                let complete = file.state == DownloadState::Completed;
                return Ok(with(
                    clicked,
                    json!({
                        "file": file.destination_path.to_string_lossy(),
                        "bytes": file.received_bytes,
                        "complete": complete,
                    }),
                ));
            }
            Some(file)
                if matches!(
                    file.state,
                    DownloadState::Cancelled | DownloadState::Interrupted
                ) =>
            {
                return Err("The download stopped before it finished.".to_owned());
            }
            None if waited => {
                return Err("The click was made, and no download started.".to_owned());
            }
            _ => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

async fn dialog(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let facts = acting_run(app, &step.run_id, &step.account).await?;
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let accept = match step.text("op") {
        "accept" => true,
        "dismiss" => false,
        _ => return Err("Say how with op: accept or dismiss.".to_owned()),
    };
    dialogs::expect(
        view.id(),
        dialogs::Next {
            accept,
            text: step.arguments["text"].as_str().map(str::to_owned),
            asks: (!is_local(&view)).then_some(facts),
        },
    );
    Ok(with(about(&tab, &view), json!({ "next": step.text("op") })))
}

async fn recorded(app: &AppHandle, step: &Step, action: PageStep) -> Result<Value, String> {
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let before = about(&tab, &view);
    record::start(&view).await?;
    let most = step.arguments["limit"].as_u64().unwrap_or(50).clamp(1, 200);
    let most = usize::try_from(most).unwrap_or(50);
    let query = step.text("query");
    let found = match step.text("requestId") {
        _ if action == PageStep::Console => {
            record::console(view.id(), query, step.text("level"), most)
        }
        "" => record::requests(view.id(), query, most),
        wanted => record::request(&view, wanted).await?,
    };
    seen(step, &tab, &view, &before, found).await
}

async fn intercept(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let facts = acting_run(app, &step.run_id, &step.account).await?;
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let patterns = || {
        let given: Vec<String> = step.arguments["patterns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if given.is_empty() {
            return Err("Say which addresses with patterns, such as */api/users*.".to_owned());
        }
        Ok(given)
    };
    match step.text("op") {
        "list" => {}
        "clear" => rules::clear(&view).await?,
        "block" => {
            let rule = Rule {
                patterns: patterns()?,
                answer: None,
            };
            rules::add(&view, rule).await?;
        }
        "answer" => {
            let patterns = patterns()?;
            // An answer can be a script, which then runs as the website's own.
            let what = format!("its own answers to {}", patterns.join(", "));
            agree(&view, &facts, OTHER_KIND, &what).await?;
            let status = step.arguments["status"].as_u64().unwrap_or(200);
            let status = u16::try_from(status).unwrap_or(200).clamp(100, 599);
            let body = step.arguments["content"].as_str().unwrap_or("").to_owned();
            let rule = Rule {
                patterns,
                answer: Some((status, body)),
            };
            rules::add(&view, rule).await?;
        }
        _ => return Err("Say what to do with op: block, answer, list or clear.".to_owned()),
    }
    Ok(with(about(&tab, &view), rules::list(view.id())))
}

const VALUES: &str = "Values are given only for pages this computer serves.";

async fn cookies(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let facts = acting_run(app, &step.run_id, &step.account).await?;
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let url = view.url()?.to_string();
    let found = view
        .cdp("Network.getCookies", json!({ "urls": [url] }))
        .await?;
    let held: Vec<&Value> = found["cookies"].as_array().into_iter().flatten().collect();
    let name = step.text("name");
    let named = || {
        if name.is_empty() {
            Err("Say which cookie with name.".to_owned())
        } else {
            Ok(name)
        }
    };
    match step.text("op") {
        "list" => {
            let local = is_local(&view);
            let rows: Vec<Value> = held
                .iter()
                .map(|cookie| {
                    let mut row = json!({
                        "name": cookie["name"], "domain": cookie["domain"], "path": cookie["path"],
                        "expires": cookie["expires"], "secure": cookie["secure"],
                        "httpOnly": cookie["httpOnly"], "sameSite": cookie["sameSite"],
                        "bytes": cookie["size"],
                    });
                    if local {
                        row["value"] = cookie["value"].clone();
                    }
                    row
                })
                .collect();
            let mut answer = json!({ "cookies": rows });
            if !local {
                answer["note"] = json!(VALUES);
            }
            return Ok(with(about(&tab, &view), answer));
        }
        "set" => {
            let cookie = named()?;
            agree(&view, &facts, OTHER_KIND, &format!("new cookie {cookie}")).await?;
            let mut asked = json!({
                "name": cookie, "value": step.arguments["text"].as_str().unwrap_or(""), "url": url,
            });
            for part in ["domain", "path"] {
                if !step.text(part).is_empty() {
                    asked[part] = json!(step.text(part));
                }
            }
            if view.cdp("Network.setCookie", asked).await?["success"] == false {
                return Err("The browser didn't take that cookie.".to_owned());
            }
        }
        op @ ("delete" | "clear") => {
            let wanted = if op == "delete" { named()? } else { "" };
            let gone: Vec<&&Value> = held
                .iter()
                .filter(|cookie| wanted.is_empty() || cookie["name"] == wanted)
                .collect();
            if gone.is_empty() {
                return Err("This page has no such cookie.".to_owned());
            }
            agree(
                &view,
                &facts,
                "delete",
                &format!("{} of its cookies", gone.len()),
            )
            .await?;
            for cookie in gone {
                let which = json!({
                    "name": cookie["name"], "domain": cookie["domain"], "path": cookie["path"],
                });
                view.cdp("Network.deleteCookies", which).await?;
            }
        }
        _ => return Err("Say what to do with op: list, set, delete or clear.".to_owned()),
    }
    Ok(with(about(&tab, &view), json!({ "done": step.text("op") })))
}

async fn storage(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let facts = acting_run(app, &step.run_id, &step.account).await?;
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let op = step.text("op");
    let kind = match op {
        "list" | "get" => "",
        "set" => OTHER_KIND,
        "delete" | "clear" => "delete",
        _ => return Err("Say what to do with op: list, get, set, delete or clear.".to_owned()),
    };
    if !kind.is_empty() {
        let what = format!("{op} in what it stores here");
        agree(&view, &facts, kind, &what).await?;
    }
    let local = is_local(&view);
    let asked = json!({
        "op": op,
        "area": step.arguments["area"],
        "name": step.arguments["name"],
        "text": step.arguments["text"],
        "values": local,
    });
    let before = about(&tab, &view);
    let found = call(&view, "storage", asked).await?;
    let mut answer = json!({ "done": op });
    for part in ["entries", "value", "size", "truncated"] {
        if !found[part].is_null() {
            answer[part] = found[part].clone();
        }
    }
    if !local && kind.is_empty() {
        answer["note"] = json!(VALUES);
    }
    seen(step, &tab, &view, &before, answer).await
}

async fn emulate(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let found = rules::emulate(&view, &step.arguments).await?;
    after(step, &tab, &view, found).await
}

async fn eval(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let facts = acting_run(app, &step.run_id, &step.account).await?;
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let script = step.text("script");
    if script.is_empty() {
        return Err("Say what to run with script.".to_owned());
    }
    // The owner sees the whole script, so it has to be one they can read.
    if !is_local(&view) && script.chars().count() > 600 {
        return Err(
            "The owner is shown a script before it runs here, so keep it under 600 characters."
                .to_owned(),
        );
    }
    agree(&view, &facts, OTHER_KIND, &format!("this script: {script}")).await?;
    super::refuse_while_taken(step)?;
    let found = view
        .evaluate(format!(
            "(async () => JSON.stringify(await (async () => {{\n{script}\n}})()) ?? null)()"
        ))
        .await
        .map_err(|_| {
            "The script failed on the page. browser_console shows what it said.".to_owned()
        })?;
    let text = found.as_str().unwrap_or("null");
    let answer = if text.chars().count() > MOST_RESULT {
        let part: String = text.chars().take(MOST_RESULT).collect();
        json!({ "result": part, "truncated": true })
    } else {
        json!({ "result": serde_json::from_str::<Value>(text).unwrap_or(Value::Null) })
    };
    after(step, &tab, &view, answer).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_files_of_the_chats_folder_can_be_uploaded() {
        let folder = std::env::temp_dir().join(format!("misty-upload-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(folder.join("in/.ssh")).unwrap();
        for file in ["in/a.png", "in/.env", "in/.ssh/config", "b.png"] {
            std::fs::write(folder.join(file), "x").unwrap();
        }
        let inside = folder.join("in");
        assert!(own_file(&inside, "a.png").is_ok());
        for named in ["../b.png", ".env", ".ssh/config", "missing.png", "."] {
            assert!(own_file(&inside, named).is_err(), "{named}");
        }
        assert!(own_file(&inside, &folder.join("b.png").to_string_lossy()).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
