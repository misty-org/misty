//! Files of a Space's Library, for agents: read, made, and saved as the version after the one they were read from.
//! Nothing is ever saved over a version nobody here has seen.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::future::Future;
use std::time::Duration;

use base64::Engine as _;
use misty_office::notes::model::page::Page;
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use super::dispatch::{enc, str_field};
use super::pass::{read_at_most, PassFailure};
use super::{DispatchContext, DispatchOutput, HostMcpRun, HostMcpServer, ImageAttachment};
use crate::host::mcp::mcp_call::{blocking, note_unreachable};

/// The most a file may hold that an agent saves.
pub(super) const MOST_SAVED: usize = 50 * 1024 * 1024;
/// The most a file may hold that is read whole.
const MOST_READ: usize = 100 * 1024 * 1024;
/// More than this doesn't fit in what an agent can take in at once.
const MOST_TEXT: usize = 200_000;
/// How long a large file may take on a slow line.
const FILE_TIME: Duration = Duration::from_secs(5 * 60);
/// How often a change is made anew because someone else saved first.
const MOST_REDONE: u32 = 6;
const PAGE_MIME: &str = "application/json";
const PAGE_ENDINGS: [&str; 2] = [".page", ".notebook"];
/// How many files the Library gives at a time, and the most that are looked through.
const LIST_PAGE: usize = 200;
const MOST_LISTED: usize = 10_000;

/// What the Library knows about a file.
#[derive(Debug, Clone, Default)]
pub(super) struct FileInfo {
    pub(super) id: String,
    pub(super) name: String,
    mime: String,
    notebook: bool,
    notebook_id: String,
    parent_artifact_id: String,
    doc_type: String,
    task_id: String,
    thread_id: String,
    /// Everyone in the Space sees it.
    open: bool,
    pub(super) version: u64,
    last_version: u64,
    size: u64,
}

/// A name without the ending of what Misty makes itself.
fn title_of(name: &str) -> &str {
    PAGE_ENDINGS
        .iter()
        .find_map(|ending| strip_ending(name, ending))
        .unwrap_or(name)
}

fn strip_ending<'a>(name: &'a str, ending: &str) -> Option<&'a str> {
    let at = name.len().checked_sub(ending.len())?;
    let (title, last) = name.split_at_checked(at)?;
    (last.eq_ignore_ascii_case(ending) && !title.is_empty()).then_some(title)
}

fn is_page(name: &str) -> bool {
    title_of(name) != name
}

/// A title as a file may be called, as the app makes it.
fn file_safe(title: &str) -> String {
    let words: Vec<&str> = title
        .split(|letter: char| {
            letter.is_whitespace() || letter.is_control() || "\\/".contains(letter)
        })
        .filter(|word| !word.is_empty())
        .collect();
    let mut name = words.join(" ").trim_start_matches('.').trim().to_owned();
    while name.len() > 200 {
        name.pop();
    }
    name
}

impl FileInfo {
    fn read(info: &Value) -> Option<Self> {
        let text = |name: &str| info[name].as_str().unwrap_or_default().to_owned();
        let number = |name: &str| info[name].as_u64();
        Some(Self {
            id: info["id"].as_str().filter(|id| !id.is_empty())?.to_owned(),
            name: text("name"),
            mime: text("mime"),
            notebook: info["notebook"] == true,
            notebook_id: text("notebook_id"),
            parent_artifact_id: text("parent_artifact_id"),
            doc_type: text("doc_type"),
            task_id: text("task_id"),
            thread_id: text("thread_id"),
            open: info["open"] == true,
            version: number("current_version")?,
            last_version: number("last_version")?,
            size: ["size", "byte_size"]
                .iter()
                .find_map(|name| number(name))
                .unwrap_or(0),
        })
    }

    /// What an agent is told about a file.
    pub(super) fn shown(&self) -> Value {
        let mut out = json!({
            "id": self.id,
            "title": title_of(&self.name),
            "kind": self.kind(),
            "version": self.version,
            "whoSeesIt": if self.open { "everyone in the Space" } else { "only your owner" },
        });
        if !is_page(&self.name) {
            out["name"] = json!(self.name);
        }
        if !self.notebook_id.is_empty() {
            out["notebookId"] = json!(self.notebook_id);
        }
        if !self.parent_artifact_id.is_empty() {
            out["parentArtifactId"] = json!(self.parent_artifact_id);
        }
        if !self.doc_type.is_empty() {
            out["docType"] = json!(self.doc_type);
        }
        if !self.task_id.is_empty() {
            out["taskId"] = json!(self.task_id);
        }
        if !self.thread_id.is_empty() {
            out["threadId"] = json!(self.thread_id);
        }
        out
    }

    fn kind(&self) -> &str {
        let ending = self
            .name
            .rsplit_once('.')
            .map(|(_, ending)| ending.to_ascii_lowercase())
            .unwrap_or_default();
        match ending.as_str() {
            _ if self.notebook => "notebook",
            "page" => "page",
            "docx" | "doc" | "odt" | "rtf" => "document",
            "xlsx" | "xls" | "ods" | "csv" | "tsv" => "spreadsheet",
            "pptx" | "ppt" | "odp" => "presentation",
            _ => "file",
        }
    }
}

/// Which tool a file is for, when it isn't one that is read or written as text.
fn own_tool(name: &str) -> Option<&'static str> {
    let ending = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ending.as_str() {
        "page" | "notebook" => "notebook",
        "docx" | "doc" | "odt" | "rtf" => "docs",
        "xlsx" | "xls" | "ods" => "sheets",
        "pptx" | "ppt" => "slides",
        _ => return None,
    })
}

/// Where somebody is in a Space's Library.
#[derive(Clone, Copy)]
pub(super) struct Library<'a> {
    pub(super) server: &'a HostMcpServer,
    pub(super) config: &'a HostMcpRun,
    pub(super) ctx: &'a DispatchContext<'a>,
    pub(super) base: &'a str,
    pub(super) space: &'a str,
}

impl<'a> Library<'a> {
    pub(super) fn of(
        server: &'a HostMcpServer,
        config: &'a HostMcpRun,
        ctx: &'a DispatchContext<'a>,
        args: &'a Value,
    ) -> Result<Self, String> {
        Ok(Self {
            server,
            config,
            ctx,
            base: server.require_server_base(config)?,
            space: str_field(args, "spaceId"),
        })
    }

    fn url(&self, rest: &str) -> String {
        format!("{}/spaces/{}/artifacts{rest}", self.base, enc(self.space))
    }

    async fn send(
        &self,
        method: Method,
        rest: &str,
        body: Option<Value>,
    ) -> Result<Value, PassFailure> {
        self.server
            .change_on_server(self.config, self.ctx, method, &self.url(rest), body)
            .await
    }

    pub(super) async fn info(&self, id: &str) -> Result<FileInfo, String> {
        let info = self
            .send(Method::GET, &format!("/{}", enc(id)), None)
            .await
            .map_err(|why| why.to_string())?;
        FileInfo::read(&info).ok_or_else(|| "Misty's server didn't say what that file is.".into())
    }

    /// Every file the owner sees.
    async fn all(&self) -> Result<Vec<FileInfo>, String> {
        let mut files = Vec::new();
        let mut cursor = String::new();
        loop {
            let mut query = format!("?limit={LIST_PAGE}");
            if !cursor.is_empty() {
                query = format!("{query}&cursor={}", enc(&cursor));
            }
            let page = self
                .send(Method::GET, &query, None)
                .await
                .map_err(|why| why.to_string())?;
            let list = page["artifacts"].as_array().cloned().unwrap_or_default();
            files.extend(list.iter().filter_map(FileInfo::read));
            cursor = page["next_cursor"].as_str().unwrap_or_default().to_owned();
            if cursor.is_empty() || list.is_empty() || files.len() >= MOST_LISTED {
                return Ok(files);
            }
        }
    }

    pub(super) async fn bytes(&self, id: &str, version: u64) -> Result<Vec<u8>, String> {
        let url = self.url(&format!("/{}/content?version={version}", enc(id)));
        self.server
            .run_pass_bytes(self.config, self.ctx, &url, MOST_READ, FILE_TIME)
            .await
            .map_err(|why| format!("That file couldn't be read. {why}"))
    }

    /// Puts bytes where files are kept, and gives what they go by until something is made of them. `next_of` is the file
    /// they are a new version of, because changing one and making one can have different permissions.
    async fn upload(&self, bytes: &[u8], next_of: Option<&str>) -> Result<String, String> {
        if bytes.is_empty() {
            return Err("There is nothing to save: it is empty.".into());
        }
        if bytes.len() > MOST_SAVED {
            return Err(format!(
                "That is over the limit of {} MB.",
                MOST_SAVED / (1024 * 1024)
            ));
        }
        let said = |why: PassFailure| format!("The file couldn't be saved. {why}");
        let about = next_of
            .map(|id| format!("?artifact_id={}", enc(id)))
            .unwrap_or_default();
        let sha = hex::encode(Sha256::digest(bytes));
        let started = self
            .send(
                Method::POST,
                &format!("/uploads{about}"),
                Some(json!({ "sha256": sha, "size": bytes.len() })),
            )
            .await
            .map_err(said)?;
        let id = started["upload_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or("Misty's server didn't take the file.")?;
        if started["present"] == true {
            return Ok(id.to_owned());
        }
        let single = &started["single"];
        let address = single["url"]
            .as_str()
            .ok_or("Misty's server didn't say where the file goes.")?;
        let method = single["method"]
            .as_str()
            .and_then(|method| Method::from_bytes(method.as_bytes()).ok())
            .unwrap_or(Method::PUT);
        let headers: Vec<(&str, &str)> = single["headers"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, value)| Some((name.as_str(), value.as_str()?)))
            .collect();
        self.put(method, address, &headers, bytes).await?;
        self.send(
            Method::POST,
            &format!("/uploads/{}/complete{about}", enc(id)),
            Some(json!({})),
        )
        .await
        .map_err(said)?;
        Ok(id.to_owned())
    }

    /// Sending the same bytes to the same place again changes nothing, so a lost answer is no trouble.
    async fn put(
        &self,
        method: Method,
        address: &str,
        headers: &[(&str, &str)],
        bytes: &[u8],
    ) -> Result<(), String> {
        let mut last = String::new();
        for again in 0..3_u32 {
            if again > 0 {
                tokio::time::sleep(Duration::from_millis(300 * u64::from(again))).await;
            }
            let mut sending = self
                .server
                .http_client()
                .request(method.clone(), address)
                .timeout(FILE_TIME)
                .body(bytes.to_vec());
            for (name, value) in headers {
                sending = sending.header(*name, *value);
            }
            match sending.send().await {
                Ok(answer) if answer.status().is_success() => return Ok(()),
                Ok(answer) => {
                    let status = answer.status();
                    let why = read_at_most(answer, 64 * 1024).await.unwrap_or_default();
                    last = format!("{status} {}", String::from_utf8_lossy(&why));
                    if status.is_client_error() && status != StatusCode::TOO_MANY_REQUESTS {
                        break;
                    }
                }
                Err(why) => last = why.without_url().to_string(),
            }
        }
        note_unreachable();
        Err(format!(
            "The file couldn't be sent to where files are kept: {}",
            last.trim()
        ))
    }

    fn actor_label(&self) -> String {
        if !self.config.bot_id.is_empty() {
            format!("Bot ({})", self.config.provider)
        } else if !self.config.provider.is_empty() {
            self.config.provider.clone()
        } else {
            "Agent".to_string()
        }
    }

    async fn make(&self, mut place: Value, bytes: &[u8]) -> Result<FileInfo, String> {
        place["upload_id"] = json!(self.upload(bytes, None).await?);
        place["actor_kind"] = json!("agent");
        place["actor_agent_label"] = json!(self.actor_label());
        if !self.config.session_id.is_empty() {
            place["actor_conversation_id"] = json!(self.config.session_id);
        }
        let made = self
            .send(Method::POST, "", Some(place))
            .await
            .map_err(|why| why.to_string())?;
        FileInfo::read(&made).ok_or_else(|| "Misty's server didn't say what it made.".into())
    }

    /// Saves what `make` makes of a file as its next version. When someone else saves first, it is made anew from what
    /// they saved, unless the agent named the version it worked from.
    pub(super) async fn change<T, F>(
        &self,
        id: &str,
        read_from: Option<u64>,
        make: impl Fn(FileInfo, Vec<u8>) -> F,
    ) -> Result<(FileInfo, T), String>
    where
        F: Future<Output = Result<(Option<Vec<u8>>, T), String>>,
    {
        let mut redone = 0;
        loop {
            let info = self.info(id).await?;
            if let Some(version) = read_from.filter(|version| *version != info.version) {
                return Err(format!(
                    "It changed since you read version {version}: it is at version {} now. Read it again, then make your change on what it says now.",
                    info.version
                ));
            }
            let bytes = self.bytes(id, info.version).await?;
            let (saved, answer) = make(info.clone(), bytes.clone()).await?;
            let Some(saved) = saved.filter(|saved| *saved != bytes) else {
                return Ok((info, answer));
            };
            let upload = self.upload(&saved, Some(id)).await?;
            let mut next = json!({
                "upload_id": upload,
                "version": info.last_version + 1,
                "actor_kind": "agent",
                "actor_agent_label": self.actor_label(),
            });
            if !self.config.session_id.is_empty() {
                next["actor_conversation_id"] = json!(self.config.session_id);
            }
            let kept = self
                .send(Method::POST, &format!("/{}/versions", enc(id)), Some(next))
                .await;
            match kept {
                Ok(kept) => return Ok((FileInfo::read(&kept).unwrap_or(info), answer)),
                Err(why)
                    if why.code == "version_conflict"
                        && read_from.is_none()
                        && redone < MOST_REDONE =>
                {
                    redone += 1;
                }
                Err(why) => return Err(why.to_string()),
            }
        }
    }

    /// What the Library calls the pages that a page links to.
    async fn said(&self, page: &Page) -> String {
        let asked = RefCell::new(BTreeSet::new());
        let plain = page.markdown(&|id| {
            asked.borrow_mut().insert(id.to_owned());
            None
        });
        let asked = asked.into_inner();
        if asked.is_empty() {
            return plain;
        }
        let Ok(files) = self.all().await else {
            return plain;
        };
        page.markdown(&|id| {
            let file = files.iter().find(|file| file.id == id)?;
            Some(title_of(&file.name).to_owned())
        })
    }

    async fn page_answer(&self, info: &FileInfo, page: &Page) -> Result<Value, String> {
        let mut out = info.shown();
        let title = page.title();
        if !title.is_empty() {
            out["title"] = json!(title);
        }
        out["markdown"] = json!(self.said(page).await);
        if info.notebook {
            let inside: Vec<Value> = self
                .all()
                .await?
                .iter()
                .filter(|file| file.notebook_id == info.id)
                .map(FileInfo::shown)
                .collect();
            out["pages"] = json!(inside);
        }
        Ok(out)
    }

    async fn notebook(&self, id: &str) -> Result<FileInfo, String> {
        let there = self.info(id).await?;
        if there.notebook {
            Ok(there)
        } else {
            Err(format!("{id} isn't a notebook."))
        }
    }
}

/// A page's own file as text, or why it isn't one.
fn page_of(info: &FileInfo, bytes: &[u8]) -> Result<Page, String> {
    if !is_page(&info.name) {
        return Err(match own_tool(&info.name) {
            Some(tool) => format!("{} isn't a page. Use the {tool} tools for it.", info.name),
            None => format!(
                "{} isn't a page. Use library_read and library_save for it.",
                info.name
            ),
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "This page's file is damaged.".to_owned())?;
    Page::read(text).map_err(|why| why.to_string())
}

fn picture(mime: &str, bytes: &[u8]) -> Option<ImageAttachment> {
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    ) {
        return None;
    }
    let data_base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    (data_base64.len() <= crate::host::remote::app_calls::MOST_PICTURE_BASE64).then(|| {
        ImageAttachment {
            data_base64,
            mime_type: mime.to_owned(),
        }
    })
}

fn as_text(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    (!text.contains('\0')).then_some(text)
}

/// The first `most` characters, and whether there were more.
fn cut(text: &str, most: usize) -> (&str, bool) {
    match text.char_indices().nth(most) {
        Some((at, _)) => (&text[..at], true),
        None => (text, false),
    }
}

impl HostMcpServer {
    pub(super) async fn exec_library_read(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        let library = Library::of(self, config, ctx, args)?;
        let info = library.info(str_field(args, "artifactId")).await?;
        let version = args["version"].as_u64().unwrap_or(info.version);
        let mut out = info.shown();
        out["version"] = json!(version);
        out["size"] = json!(info.size);
        if is_page(&info.name) {
            let bytes = library.bytes(&info.id, version).await?;
            let page = page_of(&info, &bytes)?;
            let mut answer = library.page_answer(&info, &page).await?;
            answer["version"] = json!(version);
            return Ok(DispatchOutput::json(answer));
        }
        if let Some(tool) = own_tool(&info.name) {
            return Err(format!(
                "{} isn't text. Read it with {tool}_read.",
                info.name
            ));
        }
        let bytes = library.bytes(&info.id, version).await?;
        if let Some(picture) = picture(&info.mime, &bytes) {
            return Ok(DispatchOutput::with_images(out, vec![picture]));
        }
        let Some(text) = as_text(&bytes) else {
            return Err(format!(
                "{} ({}, {} bytes) isn't text, so it can't be read here.",
                info.name,
                info.mime,
                bytes.len()
            ));
        };
        let (shown, more) = cut(text, MOST_TEXT);
        out["text"] = json!(shown);
        if more {
            out["cut"] = json!(format!("Only the first {MOST_TEXT} characters are here."));
        }
        Ok(DispatchOutput::json(out))
    }

    pub(super) async fn exec_library_save(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let library = Library::of(self, config, ctx, args)?;
        let id = str_field(args, "artifactId");
        let path = str_field(args, "path");
        let name = match (str_field(args, "name"), path) {
            ("", path) => path.rsplit(['/', '\\']).next().unwrap_or_default(),
            (name, _) => name,
        };
        let mut bytes = self.bytes_to_save(config, args)?;
        let only_words = path.is_empty() && str_field(args, "contentBase64").is_empty();
        if id.is_empty() && only_words {
            // Words for a new .docx, .xlsx or .pptx become a real one.
            if let Some(words) = as_text(&bytes) {
                if let Some(file) = blocking(|| crate::documents::document_from_text(name, words))?
                {
                    bytes = file;
                }
            }
        }
        let check = |name: &str| -> Result<(), String> {
            match own_tool(name) {
                Some("notebook") => Err(format!(
                    "{name} is a page. Write it with notebook_create or notebook_write."
                )),
                // These are archives. Words saved under such a name would only be a broken file.
                Some(tool)
                    if name.to_ascii_lowercase().ends_with('x') && !bytes.starts_with(b"PK") =>
                {
                    Err(format!(
                        "That isn't what a {name} file holds. Change one with {tool}_edit."
                    ))
                }
                _ => Ok(()),
            }
        };
        if !id.is_empty() {
            if !str_field(args, "notebookId").is_empty() {
                return Err(
                    "Move a file with notebook_move, and save it without notebookId.".into(),
                );
            }
            let (kept, ()) = library
                .change(id, args["baseVersion"].as_u64(), |info, _| {
                    let next = check(&info.name).map(|()| (Some(bytes.clone()), ()));
                    async move { next }
                })
                .await?;
            return Ok(kept.shown());
        }
        if name.is_empty() {
            return Err("Give it a name, with its ending, such as report.csv.".into());
        }
        check(name)?;
        let mime = match str_field(args, "mime") {
            "" if as_text(&bytes).is_some() => "text/plain",
            "" => super::office::mime_of(name),
            mime => mime,
        };
        let mut place = json!({ "name": name, "mime": mime });
        let into = str_field(args, "notebookId");
        if !into.is_empty() {
            place["notebook_id"] = json!(library.notebook(into).await?.id);
        }
        Ok(library.make(place, &bytes).await?.shown())
    }

    /// What an agent wants kept: a file of its own, or what it wrote in the call.
    fn bytes_to_save(&self, config: &HostMcpRun, args: &Value) -> Result<Vec<u8>, String> {
        let path = str_field(args, "path");
        if !path.is_empty() {
            let folders = self.run_folders(config);
            return blocking(|| folders.read_bytes(path, MOST_SAVED)).map(|(bytes, _)| bytes);
        }
        if let Some(data) = args["contentBase64"]
            .as_str()
            .filter(|data| !data.is_empty())
        {
            return base64::engine::general_purpose::STANDARD
                .decode(data)
                .map_err(|why| format!("contentBase64 isn't base64: {why}"));
        }
        match args["content"].as_str() {
            Some(text) => Ok(text.as_bytes().to_vec()),
            None => Err(
                "Say what to save: `path` of a file you made, `content`, or `contentBase64`."
                    .into(),
            ),
        }
    }

    pub(super) async fn exec_notebook_create(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let library = Library::of(self, config, ctx, args)?;
        let title = str_field(args, "title");
        let name = file_safe(title);
        if name.is_empty() {
            return Err("Give it a title.".into());
        }
        let notebook = str_field(args, "kind").eq_ignore_ascii_case("notebook");
        let into = str_field(args, "notebookId");
        let parent_id = str_field(args, "parentArtifactId");
        let doc_type = str_field(args, "docType").to_ascii_lowercase();
        let task_id = str_field(args, "taskId");
        let thread_id = str_field(args, "threadId");
        if notebook && !into.is_empty() {
            return Err("A notebook can't go into another notebook.".into());
        }
        let ending = PAGE_ENDINGS[usize::from(notebook)];
        let mut place = json!({ "name": format!("{name}{ending}"), "mime": PAGE_MIME });
        if notebook {
            place["notebook"] = json!(true);
        } else if !parent_id.is_empty() {
            place["parent_artifact_id"] = json!(library.info(parent_id).await?.id);
        } else if into.is_empty() {
            place["shared"] = json!(false);
        } else {
            place["notebook_id"] = json!(library.notebook(into).await?.id);
        }
        if !doc_type.is_empty() {
            place["doc_type"] = json!(doc_type);
        }
        if !task_id.is_empty() {
            place["task_id"] = json!(task_id);
        }
        if !thread_id.is_empty() {
            place["thread_id"] = json!(thread_id);
        }
        let file = Page::new(title, args["markdown"].as_str().unwrap_or_default()).file();
        Ok(library.make(place, file.as_bytes()).await?.shown())
    }

    pub(super) async fn exec_notebook_read(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let library = Library::of(self, config, ctx, args)?;
        let info = library.info(str_field(args, "artifactId")).await?;
        let bytes = library.bytes(&info.id, info.version).await?;
        let page = page_of(&info, &bytes)?;
        library.page_answer(&info, &page).await
    }

    pub(super) async fn exec_notebook_write(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let library = Library::of(self, config, ctx, args)?;
        let markdown = args["markdown"].as_str().unwrap_or_default();
        let find = args["find"].as_str().unwrap_or_default();
        let every = args["all"].as_bool().unwrap_or(false);
        let whole = str_field(args, "mode").eq_ignore_ascii_case("replace");
        if whole && !find.is_empty() {
            return Err("Use `find` to change one passage or `mode: replace` to rewrite the page, not both.".into());
        }
        let write = |info: FileInfo, bytes: Vec<u8>| {
            let written = page_of(&info, &bytes).and_then(|page| {
                let count = if !find.is_empty() {
                    page.replace(find, markdown, every)
                } else if whole {
                    page.rewrite(markdown).map(|()| 0)
                } else {
                    page.append(markdown).map(|()| 0)
                };
                let count = count.map_err(|why| why.to_string())?;
                Ok((Some(page.file().into_bytes()), count))
            });
            async move { written }
        };
        let (kept, count) = library
            .change(str_field(args, "artifactId"), None, write)
            .await?;
        let mut out = kept.shown();
        if count > 0 {
            out["replaced"] = json!(count);
        }
        out["undo"] = json!("library_version_restore with the version before this one.");
        Ok(out)
    }

    pub(super) async fn exec_notebook_move(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let library = Library::of(self, config, ctx, args)?;
        let info = library.info(str_field(args, "artifactId")).await?;
        let into = str_field(args, "notebookId");
        let parent_id = str_field(args, "parentArtifactId");
        let mut patch = serde_json::Map::new();
        if args.get("parentArtifactId").is_some() {
            if !parent_id.is_empty() {
                library.info(parent_id).await?;
            }
            patch.insert("parent_artifact_id".into(), json!(parent_id));
        }
        if args.get("notebookId").is_some() || patch.is_empty() {
            if info.notebook && !into.is_empty() {
                return Err("A notebook can't go into another notebook.".into());
            }
            if !into.is_empty() {
                library.notebook(into).await?;
            }
            patch.insert("notebook_id".into(), json!(into));
        }
        // The server keeps private what was private, wherever it goes.
        let moved = library
            .send(
                Method::PATCH,
                &format!("/{}", enc(&info.id)),
                Some(Value::Object(patch)),
            )
            .await
            .map_err(|why| why.to_string())?;
        Ok(FileInfo::read(&moved).unwrap_or(info).shown())
    }

    /// Reads elements and play-through flows from a Space whiteboard `.whiteboard` artifact.
    pub(super) async fn exec_canvas_read(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let library = Library::of(self, config, ctx, args)?;
        let info = library.info(str_field(args, "artifactId")).await?;
        let bytes = library.bytes(&info.id, info.version).await?;
        let parsed: Value = serde_json::from_slice(&bytes)
            .map_err(|_| "That canvas file isn't valid whiteboard JSON.".to_string())?;
        let elements: Vec<Value> = parsed["elements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|el| el["isDeleted"].as_bool() != Some(true))
            .take(500)
            .map(|el| {
                json!({
                    "id": el["id"],
                    "type": el["type"],
                    "x": el["x"],
                    "y": el["y"],
                    "width": el["width"],
                    "height": el["height"],
                    "text": el["text"],
                    "name": el["name"],
                    "strokeColor": el["strokeColor"],
                    "backgroundColor": el["backgroundColor"],
                })
            })
            .collect();
        let flows = parsed.get("flows").cloned().unwrap_or_else(|| json!([]));
        let mut out = info.shown();
        out["elements"] = json!(elements);
        out["flows"] = flows;
        Ok(out)
    }

    /// Draws shapes/text/frames/arrows and optional flows onto a Space whiteboard artifact (creating one if artifactId is omitted).
    pub(super) async fn exec_canvas_draw(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let library = Library::of(self, config, ctx, args)?;
        let incoming = args["elements"]
            .as_array()
            .filter(|arr| !arr.is_empty())
            .ok_or("Pass at least one element in `elements`.")?;
        let replace = args["replace"].as_bool().unwrap_or(false);
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut built: Vec<Value> = Vec::new();
        for (idx, item) in incoming.iter().take(200).enumerate() {
            let kind = item["type"].as_str().unwrap_or("rectangle");
            let id = item["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("el_{}", uuid::Uuid::new_v4().simple()));
            let x = item["x"].as_f64().unwrap_or((idx as f64 % 4.0) * 260.0);
            let y = item["y"]
                .as_f64()
                .unwrap_or((idx as f64 / 4.0).floor() * 180.0);
            let width =
                item["width"]
                    .as_f64()
                    .unwrap_or(if kind == "frame" { 420.0 } else { 200.0 });
            let height =
                item["height"]
                    .as_f64()
                    .unwrap_or(if kind == "frame" { 280.0 } else { 100.0 });
            let stroke = item["strokeColor"].as_str().unwrap_or("#1e1e1e");
            let bg = item["backgroundColor"].as_str().unwrap_or("transparent");
            let text_str = item["text"].as_str().unwrap_or("");
            let name_str = item["name"].as_str().unwrap_or("");
            let mut el = json!({
                "id": id,
                "type": kind,
                "x": x,
                "y": y,
                "width": width,
                "height": height,
                "angle": 0,
                "strokeColor": stroke,
                "backgroundColor": bg,
                "fillStyle": if bg == "transparent" { "solid" } else { "solid" },
                "strokeWidth": 2,
                "strokeStyle": "solid",
                "roughness": 1,
                "opacity": 100,
                "groupIds": [],
                "frameId": null,
                "roundness": { "type": 3 },
                "seed": (idx as u64 + 1) * 7919,
                "version": 1,
                "versionNonce": (idx as u64 + 1) * 104729,
                "isDeleted": false,
                "boundElements": [],
                "updated": now_ms,
                "link": null,
                "locked": false,
            });
            if kind == "frame" && !name_str.is_empty() {
                el["name"] = json!(name_str);
            }
            if kind == "arrow" || kind == "line" {
                el["points"] = json!([[0, 0], [width, height]]);
                el["startBinding"] = Value::Null;
                el["endBinding"] = Value::Null;
                el["startArrowhead"] = Value::Null;
                el["endArrowhead"] = if kind == "arrow" {
                    json!("arrow")
                } else {
                    Value::Null
                };
            }
            if kind == "text" {
                el["text"] = json!(if text_str.is_empty() {
                    name_str
                } else {
                    text_str
                });
                el["originalText"] = el["text"].clone();
                el["fontSize"] = json!(18);
                el["fontFamily"] = json!(1);
                el["textAlign"] = json!("left");
                el["verticalAlign"] = json!("top");
                el["lineHeight"] = json!(1.25);
                el["autoResize"] = json!(true);
                el["containerId"] = Value::Null;
            }
            built.push(el);
            // If a shape (rectangle/ellipse/diamond) also has `text`, add a bound text label inside it.
            if matches!(kind, "rectangle" | "ellipse" | "diamond") && !text_str.is_empty() {
                let text_id = format!("txt_{}", uuid::Uuid::new_v4().simple());
                if let Some(last) = built.last_mut() {
                    last["boundElements"] = json!([{ "id": text_id, "type": "text" }]);
                }
                built.push(json!({
                    "id": text_id,
                    "type": "text",
                    "x": x + 12.0,
                    "y": y + (height / 2.0) - 12.0,
                    "width": (width - 24.0).max(40.0),
                    "height": 24.0,
                    "angle": 0,
                    "strokeColor": stroke,
                    "backgroundColor": "transparent",
                    "fillStyle": "solid",
                    "strokeWidth": 1,
                    "strokeStyle": "solid",
                    "roughness": 1,
                    "opacity": 100,
                    "groupIds": [],
                    "frameId": null,
                    "roundness": null,
                    "seed": (idx as u64 + 17) * 3571,
                    "version": 1,
                    "versionNonce": (idx as u64 + 17) * 524287,
                    "isDeleted": false,
                    "boundElements": null,
                    "updated": now_ms,
                    "link": null,
                    "locked": false,
                    "text": text_str,
                    "originalText": text_str,
                    "fontSize": 16,
                    "fontFamily": 1,
                    "textAlign": "center",
                    "verticalAlign": "middle",
                    "lineHeight": 1.25,
                    "autoResize": true,
                    "containerId": id,
                }));
            }
        }

        let incoming_flows: Option<Vec<Value>> = args["flows"].as_array().map(|arr| {
            arr.iter()
                .map(|f| {
                    let fid = f["id"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| format!("flow_{}", uuid::Uuid::new_v4().simple()));
                    let steps: Vec<Value> = f["steps"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|s| {
                            json!({
                                "id": format!("step_{}", uuid::Uuid::new_v4().simple()),
                                "elementId": s["elementId"].as_str().unwrap_or(""),
                                "label": s["label"].as_str().unwrap_or("Step"),
                                "note": s["note"].as_str().unwrap_or(""),
                            })
                        })
                        .collect();
                    json!({
                        "id": fid,
                        "name": f["name"].as_str().unwrap_or("Flow"),
                        "steps": steps,
                    })
                })
                .collect()
        });

        let artifact_id = str_field(args, "artifactId");
        if artifact_id.is_empty() {
            let title = str_field(args, "title");
            let safe = file_safe(if title.is_empty() {
                "Untitled whiteboard"
            } else {
                title
            });
            let mut place = json!({
                "name": format!("{safe}.whiteboard"),
                "mime": "application/vnd.excalidraw+json",
                "doc_type": "canvas",
                "shared": false,
            });
            let task_id = str_field(args, "taskId");
            if !task_id.is_empty() {
                place["task_id"] = json!(task_id);
            }
            let parent_id = str_field(args, "parentArtifactId");
            if !parent_id.is_empty() {
                place["parent_artifact_id"] = json!(parent_id);
            }
            let payload = json!({
                "type": "excalidraw",
                "version": 2,
                "source": "misty",
                "elements": built,
                "appState": {},
                "files": {},
                "flows": incoming_flows.unwrap_or_default(),
            });
            let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?;
            let made = library.make(place, &bytes).await?;
            let mut out = made.shown();
            out["elementsAdded"] = json!(built.len());
            return Ok(out);
        }

        let built_clone = built.clone();
        let flows_clone = incoming_flows.clone();
        let (saved, added) = library
            .change(artifact_id, None, move |_info, bytes| {
                let built = built_clone.clone();
                let incoming_flows = flows_clone.clone();
                async move {
                    let mut doc: Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                        json!({
                            "type": "excalidraw",
                            "version": 2,
                            "source": "misty",
                            "elements": [],
                            "appState": {},
                            "files": {},
                        })
                    });
                    let mut existing: Vec<Value> = if replace {
                        Vec::new()
                    } else {
                        doc["elements"].as_array().cloned().unwrap_or_default()
                    };
                    for item in &built {
                        if let Some(id) = item["id"].as_str() {
                            if let Some(pos) =
                                existing.iter().position(|e| e["id"].as_str() == Some(id))
                            {
                                existing[pos] = item.clone();
                                continue;
                            }
                        }
                        existing.push(item.clone());
                    }
                    doc["elements"] = Value::Array(existing);
                    if let Some(flows) = incoming_flows {
                        doc["flows"] = Value::Array(flows);
                    }
                    let encoded = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
                    Ok((Some(encoded), built.len()))
                }
            })
            .await?;
        let mut out = saved.shown();
        out["elementsUpdated"] = json!(added);
        Ok(out)
    }

    /// A file made of another one, beside it.
    pub(super) async fn save_copy(
        &self,
        library: &Library<'_>,
        of: &FileInfo,
        name: &str,
        mime: &str,
        bytes: &[u8],
    ) -> Result<Value, String> {
        let mut place = json!({ "name": name, "mime": mime });
        // What is made in a notebook the Space sees is seen too, so the copy of a private file goes beside the notebook.
        let is_beside = !of.notebook_id.is_empty()
            && (of.open
                || library
                    .notebook(&of.notebook_id)
                    .await
                    .is_ok_and(|notebook| !notebook.open));
        if is_beside {
            place["notebook_id"] = json!(of.notebook_id);
        }
        Ok(library.make(place, bytes).await?.shown())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_becomes_a_name_and_back() {
        assert_eq!(file_safe("  Plan / for\nMay  "), "Plan for May");
        assert_eq!(file_safe("..."), "");
        assert!(file_safe(&"é".repeat(300)).len() <= 200);
        assert_eq!(title_of("Plan.page"), "Plan");
        assert_eq!(title_of("Launch.Notebook"), "Launch");
        assert_eq!(title_of(".page"), ".page");
        assert_eq!(title_of("naïve.csv"), "naïve.csv");
    }

    #[test]
    fn a_file_says_who_sees_it() {
        let info = FileInfo::read(&json!({
            "id": "art_1", "name": "Plan.page", "current_version": 2, "last_version": 5, "open": true, "notebook_id": "art_2",
        }))
        .unwrap();
        assert_eq!(
            info.shown(),
            json!({ "id": "art_1", "title": "Plan", "kind": "page", "version": 2, "notebookId": "art_2",
                "whoSeesIt": "everyone in the Space" })
        );
        assert_eq!(info.last_version, 5);
        assert!(
            FileInfo::read(&json!({ "id": "art_1", "name": "x" })).is_none(),
            "no version to go on"
        );
    }

    #[test]
    fn long_text_is_cut_between_letters() {
        assert_eq!(cut("äbc", 2), ("äb", true));
        assert_eq!(cut("äb", 2), ("äb", false));
        assert!(as_text(b"a\0b").is_none());
    }
}
