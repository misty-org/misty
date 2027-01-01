//! Reading a Bot's page: its text, its controls, a picture, a PDF, and what it downloaded.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use misty_cef::downloads::{DownloadManager, DownloadRecord};
use misty_cef::CefBrowserManager;
use misty_core::files::fs;
use serde_json::{json, Value};
use tauri::AppHandle;

use super::{about, check, links, ready, BotPage, Step};
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::agent_pages::page_agent::call;

const MOST_TEXT: usize = 40_000;
const MOST_TREE: usize = 24_000;
/// What a picture may take as base64. The whole answer has to fit in one 2 MB message.
pub(crate) const MOST_PICTURE: usize = 1_200_000;
const JPEG: &str = "data:image/jpeg;base64,";

/// Finds what a step names: a ref from a snapshot, such as e12, or a CSS selector.
pub(super) const PICK: &str = r#"
const pick = (selector) => {
    const ref = /^(?:ref=)?(e\d{1,7})$/.exec(selector.trim());
    if (ref) {
        const el = globalThis.__mistyAgentPageV1?.state?.refs.get(ref[1])?.el;
        return el?.isConnected ? el : null;
    }
    return document.querySelector(selector);
};
"#;

/// Runs a script of Misty's own beside the page. It answers with JSON that says `ok`.
pub(in crate::browser) async fn ask(
    view: &AgentPage,
    args: Value,
    body: &str,
) -> Result<Value, String> {
    let answer = view
        .beside(None, format!("const args = {args};\n{PICK}\n{body}"))
        .await?;
    let answer: Value =
        serde_json::from_str(&answer).map_err(|_| "The page gave no usable answer.".to_owned())?;
    if answer["ok"] == true {
        return Ok(answer);
    }
    Err(answer["error"]
        .as_str()
        .unwrap_or("The page couldn't do that.")
        .to_owned())
}

/// Checks the page once more after it was read, so what a sign-in page showed meanwhile is dropped.
async fn seen(
    app: &AppHandle,
    step: &Step,
    view: &AgentPage,
    page: &BotPage,
    before: &Value,
    more: Value,
) -> Result<Value, String> {
    if let Some(answer) = check(app, step, view, page).await? {
        return Ok(answer);
    }
    let mut answer = about(view);
    if answer["url"] != before["url"] {
        return Err("The page moved on while it was read. Read it again.".to_owned());
    }
    if let (Some(answer), Value::Object(more)) = (answer.as_object_mut(), more) {
        answer.extend(more);
    }
    links::remember(step, view).await;
    Ok(answer)
}

pub(super) async fn text(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let before = about(&view);
    let more = text_of(&view, step.text("selector")).await?;
    seen(app, step, &view, &page, &before, more).await
}

/// What a page says, or one part of it with the links in it.
pub(in crate::browser) async fn text_of(view: &AgentPage, selector: &str) -> Result<Value, String> {
    if selector.is_empty() {
        let script = format!(
            "(() => {{ const t = (document.body?.innerText || document.documentElement?.innerText || '').trim(); return {{ text: t.slice(0, {MOST_TEXT}), truncated: t.length > {MOST_TEXT} }}; }})()"
        );
        let found = view.evaluate(script).await?;
        return Ok(json!({
            "text": found["text"].as_str().unwrap_or(""),
            "truncated": found["truncated"] == true,
        }));
    }
    let found = ask(
        view,
        json!({ "selector": selector, "most": MOST_TEXT }),
        r#"
let el = null;
try { el = pick(args.selector); } catch { return JSON.stringify({ ok: false, error: "That isn't a CSS selector or a ref from a snapshot." }); }
if (!el) return JSON.stringify({ ok: false, error: "Nothing on the page matches that selector." });
const text = el.innerText ?? el.textContent ?? "";
const links = [...el.querySelectorAll("a[href]")].slice(0, 100).map((link) => ({ text: (link.innerText ?? "").trim().slice(0, 120), url: link.href }));
return JSON.stringify({ ok: true, text: text.slice(0, args.most), truncated: text.length > args.most, links });
"#,
    )
    .await?;
    Ok(json!({ "text": found["text"], "truncated": found["truncated"], "links": found["links"] }))
}

pub(super) async fn snapshot(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let before = about(&view);
    let more = tree_of(&view).await?;
    seen(app, step, &view, &page, &before, more).await
}

/// What is on a page, with a ref for everything that can be used.
pub(in crate::browser) async fn tree_of(view: &AgentPage) -> Result<Value, String> {
    let script = format!(
        r#"(() => {{
  const refs = new Map();
  let n = 0;
  const lines = [];
  const visible = (el) => {{
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  }};
  const els = document.querySelectorAll('a[href],button,input,select,textarea,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=radio],h1,h2,h3,piece,square');
  for (const el of els) {{
    if (!visible(el)) continue;
    if (n >= 800) break;
    const tag = el.tagName.toLowerCase();
    const role = el.getAttribute('role') || '';
    const label = (el.getAttribute('aria-label') || el.innerText || el.textContent || el.getAttribute('title') || el.getAttribute('placeholder') || el.getAttribute('value') || '').replace(/\s+/g, ' ').trim().slice(0, 100);
    const id = 'e' + (++n);
    refs.set(id, {{ el }});
    const extra = tag === 'a' && el.getAttribute('href') ? ` href="${{el.getAttribute('href').slice(0, 120)}}"` : '';
    const rolePart = role ? ` role=${{role}}` : '';
    lines.push(`[${{id}}] ${{tag}}${{rolePart}}${{extra}}${{label ? ' "' + label + '"' : ''}}`);
  }}
  globalThis.__mistyAgentPageV1 = {{ state: {{ refs }} }};
  const full = lines.join('\n');
  return {{ ok: true, tree: full.slice(0, {MOST_TREE}), truncated: full.length > {MOST_TREE} }};
}})()"#
    );
    let found = view.evaluate(script).await?;
    if found["ok"] != true {
        return Err("The page couldn't be read. Try again.".to_owned());
    }
    Ok(json!({ "tree": found["tree"], "truncated": found["truncated"] == true }))
}

pub(super) async fn find(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let query = step.text("query");
    if query.is_empty() {
        return Err("Say what to find.".to_owned());
    }
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let before = about(&view);
    // What is found is scrolled to, which counts as touching the page.
    if let Some(chromium) = CefBrowserManager::global() {
        chromium.bot_network_lock.record_interaction(view.id());
    }
    let more = matches_of(&view, query).await?;
    seen(app, step, &view, &page, &before, more).await
}

/// What on a page fits a description.
pub(in crate::browser) async fn matches_of(view: &AgentPage, query: &str) -> Result<Value, String> {
    let q = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".to_owned());
    let script = format!(
        r#"(() => {{
  const needle = String({q}).trim().toLowerCase();
  const refs = globalThis.__mistyAgentPageV1?.state?.refs || new Map();
  let next = refs.size + 1;
  const matches = [];
  for (const el of document.querySelectorAll('a[href],button,input,select,textarea,[role=button],[role=link],[role=tab],[role=menuitem],h1,h2,h3')) {{
    const r = el.getBoundingClientRect();
    if (!(r.width > 0 && r.height > 0)) continue;
    const text = (el.getAttribute('aria-label') || el.innerText || el.textContent || el.getAttribute('title') || '').replace(/\s+/g, ' ').trim();
    if (!text || !text.toLowerCase().includes(needle)) continue;
    const ref = 'e' + (next++);
    refs.set(ref, {{ el }});
    matches.push({{ ref, tag: el.tagName.toLowerCase(), text: text.slice(0, 120) }});
    if (matches.length >= 12) break;
  }}
  globalThis.__mistyAgentPageV1 = {{ state: {{ refs }} }};
  return {{ ok: true, matches, weak: matches.length === 0 }};
}})()"#
    );
    let found = view.evaluate(script).await?;
    if found["ok"] != true {
        return Err("The page couldn't be searched. Try again.".to_owned());
    }
    let mut more = json!({ "query": query, "matches": found["matches"] });
    if found["weak"] == true {
        more["message"] =
            json!("Nothing matched most of these words. These are guesses; read the page instead.");
    }
    Ok(more)
}

pub(super) async fn picture(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let before = about(&view);
    let more = picture_of(&view).await?;
    seen(app, step, &view, &page, &before, more).await
}

/// A picture of a page, made smaller until it fits in an answer.
pub(in crate::browser) async fn picture_of(view: &AgentPage) -> Result<Value, String> {
    for width in [1280.0, 960.0, 640.0] {
        let taken = view.picture(Some(width)).await?;
        let data = taken.strip_prefix(JPEG).unwrap_or("");
        if data.is_empty() {
            return Err("The page gave no picture.".to_owned());
        }
        if data.len() <= MOST_PICTURE {
            return Ok(json!({ "image": { "data": data, "mime": "image/jpeg" } }));
        }
    }
    Err("The picture of this page is too large. Read the page instead.".to_owned())
}

pub(super) async fn pdf(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let before = about(&view);
    let bytes = view.pdf().await?;
    // Nothing is saved before the page is known to be the same one still.
    let mut answer = seen(app, step, &view, &page, &before, json!({})).await?;
    if answer["needsSignIn"] == true {
        return Ok(answer);
    }
    let name = pdf_name(step.text("filename"), &view.title());
    answer["file"] = saved_pdf(&step.folder, name, bytes).await?;
    Ok(answer)
}

/// Saves a PDF as a new file, and says where it is.
pub(in crate::browser) async fn saved_pdf(
    folder: &Path,
    name: String,
    bytes: Vec<u8>,
) -> Result<Value, String> {
    let (size, folder) = (bytes.len(), folder.to_owned());
    let saved = tauri::async_runtime::spawn_blocking(move || save_new(&folder, &name, &bytes))
        .await
        .map_err(|error| error.to_string())??;
    Ok(json!({
        "name": saved.file_name().and_then(|name| name.to_str()).unwrap_or(""),
        "path": saved.to_string_lossy(),
        "bytes": size,
    }))
}

pub(in crate::browser) fn pdf_name(asked: &str, title: &str) -> String {
    // A name that was asked for loses its folders. A title may hold slashes that mean nothing.
    let named = if asked.is_empty() {
        title.replace(['/', '\\'], "-")
    } else {
        asked.replace('\\', "/")
    };
    let named = if named.trim().is_empty() {
        "page"
    } else {
        named.trim()
    };
    let name = DownloadManager::sanitize_filename(named);
    let stem = name
        .strip_suffix(".pdf")
        .or_else(|| name.strip_suffix(".PDF"))
        .unwrap_or(&name);
    let stem: String = stem.chars().take(120).collect();
    format!("{stem}.pdf")
}

/// Saves a new file in the job's folder. It never writes over a file, or through a link someone put there.
pub(super) fn save_new(folder: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    if !folder.is_absolute() {
        return Err("The job's folder can't be used.".to_owned());
    }
    let folder =
        fs::canonicalize(folder).map_err(|_| "The job's folder can't be used.".to_owned())?;
    let stem = name.strip_suffix(".pdf").unwrap_or(name);
    for number in 1..=200 {
        let path = if number == 1 {
            folder.join(name)
        } else {
            folder.join(format!("{stem} ({number}).pdf"))
        };
        if fs::symlink_metadata(&path).is_ok() {
            continue;
        }
        let made = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match made {
            Ok(mut file) => {
                return file
                    .write_all(bytes)
                    .map(|()| path)
                    .map_err(|error| format!("The PDF couldn't be saved: {error}"));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("The PDF couldn't be saved: {error}")),
        }
    }
    Err("The job's folder already has too many files with this name.".to_owned())
}

/// The files this job's pages saved, newest first.
pub(super) fn downloads(step: &Step) -> Value {
    let folder = fs::canonicalize(&step.folder)
        .unwrap_or_else(|_| step.folder.clone())
        .join("downloads");
    downloaded(|file| file.destination_path.parent() == Some(folder.as_path()))
}

/// The downloads that fit, newest first.
pub(in crate::browser) fn downloaded(fits: impl Fn(&DownloadRecord) -> bool) -> Value {
    let found: Vec<Value> = CefBrowserManager::global()
        .map(|chromium| chromium.downloads.list())
        .unwrap_or_default()
        .into_iter()
        .filter(|file| fits(file))
        .take(100)
        .map(|file| {
            json!({
                "name": file.destination_path.file_name().and_then(|name| name.to_str()).unwrap_or(""),
                "path": file.destination_path.to_string_lossy(),
                "url": file.url,
                "mime": file.mime_type,
                "bytes": file.received_bytes,
                "totalBytes": file.total_bytes,
                "state": file.state,
            })
        })
        .collect();
    json!({ "downloads": found })
}
