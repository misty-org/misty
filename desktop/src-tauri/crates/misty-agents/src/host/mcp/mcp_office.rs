//! Documents, spreadsheets and presentations of a Library, worked on without a window. An edit is made on the newest
//! version and saved as the one after it.

use std::sync::Arc;

use crate::documents::headless_office::{
    ArtifactKey, HeadlessOfficeWorker, InMemoryArtifactStore, OfficeCommand, OfficeWorkerRequest,
    OfficeWorkerResult, StoredArtifact,
};
use crate::tools::HeadlessOfficeAction as Office;
use base64::Engine as _;
use serde_json::{json, Value};

use super::dispatch::str_field;
use super::files::{FileInfo, Library};
use super::{
    report_progress, DispatchContext, DispatchOutput, HostMcpRun, HostMcpServer, ImageAttachment,
};

/// A page as a picture, as sharp as an agent can take in.
const WIDTHS: [u32; 4] = [1024, 768, 512, 384];
/// What a document can be exported to.
const EXPORTS: [&str; 6] = ["md", "txt", "html", "docx", "pdf", "odt"];
/// More than this doesn't fit in what an agent can take in at once.
const MOST_TEXT: usize = 200_000;

/// The file a run works on, as the office engine wants it.
fn stored(info: &FileInfo, bytes: Vec<u8>) -> StoredArtifact {
    StoredArtifact {
        key: ArtifactKey::new("library", info.id.clone()),
        filename: info.name.clone(),
        version: info.version,
        bytes,
    }
}

/// What came of a command, and the file it left behind.
struct Worked {
    result: OfficeWorkerResult,
    /// The changed file, and its name when it had to become one of another kind.
    file: Option<(Vec<u8>, Option<String>)>,
}

async fn work(
    info: &FileInfo,
    bytes: Vec<u8>,
    author: String,
    copy_name: Option<String>,
    command: OfficeCommand,
) -> Result<Worked, String> {
    let file = stored(info, bytes);
    let key = file.key.clone();
    let store = Arc::new(InMemoryArtifactStore::default());
    store.insert(file);
    let result = HeadlessOfficeWorker::new(Arc::clone(&store))
        .execute(OfficeWorkerRequest {
            key: key.clone(),
            base_version: command.is_mutating().then_some(info.version),
            author: Some(author),
            converted_copy_name: copy_name,
            command,
        })
        .await
        .map_err(|why| why.to_string())?;
    let file = if result.changed && result.saved {
        let copy = result.converted_copy.as_ref();
        let kept = match copy {
            Some(copy) => ArtifactKey::new(key.space_id, copy.artifact_id.clone()),
            None => key,
        };
        let kept = store.get(&kept).ok_or("The changed file got lost.")?;
        Some((kept.bytes, copy.map(|copy| copy.filename.clone())))
    } else {
        None
    };
    Ok(Worked { result, file })
}

fn list(args: &Value, name: &str) -> Result<Vec<Value>, String> {
    match args[name].as_array() {
        Some(list) if !list.is_empty() => Ok(list.clone()),
        _ => Err(format!(
            "Say what to change: `{name}` is a list of one or more steps."
        )),
    }
}

fn index(args: &Value, name: &str) -> u32 {
    args[name]
        .as_u64()
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or(0)
}

/// How a run signs what it changes in a file.
fn author_of(config: &HostMcpRun) -> String {
    if config.bot_id.is_empty() {
        "Agent".to_owned()
    } else {
        format!("bot:{}", config.bot_id)
    }
}

pub(crate) fn mime_of(name: &str) -> &'static str {
    match name
        .rsplit_once('.')
        .map(|(_, ending)| ending.to_ascii_lowercase())
        .as_deref()
    {
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        Some("pdf") => "application/pdf",
        Some("md") => "text/markdown",
        Some("htm" | "html") => "text/html",
        Some("txt") => "text/plain",
        _ => "application/octet-stream",
    }
}

impl HostMcpServer {
    pub(super) async fn exec_headless_office(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        action: Office,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        report_progress("Opening the file...").await;
        let library = Library::of(self, config, ctx, args)?;
        let id = str_field(args, "artifactId");
        match action {
            Office::DocsEdit | Office::SheetsEdit | Office::SlidesEdit => self
                .edit_office_file(&library, id, action, args)
                .await
                .map(DispatchOutput::json),
            Office::DocsRender | Office::SlidesRender => {
                self.picture_of(&library, id, action, args).await
            }
            Office::DocsExport => self
                .export_document(&library, id, args)
                .await
                .map(DispatchOutput::json),
            Office::DocsRead | Office::DocsFind | Office::SheetsRead | Office::SlidesRead => {
                let command = match action {
                    Office::DocsFind => OfficeCommand::DocsFind {
                        query: str_field(args, "query").to_owned(),
                        match_case: args["matchCase"].as_bool().unwrap_or(false),
                    },
                    Office::SheetsRead => OfficeCommand::SheetsRead {
                        sheet: args.get("sheet").filter(|sheet| !sheet.is_null()).cloned(),
                        range: args["range"].as_str().map(str::to_owned),
                    },
                    Office::SlidesRead => OfficeCommand::SlidesRead {
                        slide: args
                            .get("slide")
                            .is_some_and(Value::is_u64)
                            .then(|| index(args, "slide")),
                    },
                    _ => OfficeCommand::DocsRead,
                };
                let info = library.info(id).await?;
                let bytes = library.bytes(id, info.version).await?;
                let read = work(&info, bytes, author_of(config), None, command).await?;
                let mut out = info.shown();
                out["data"] = read.result.data;
                Ok(DispatchOutput::json(out))
            }
        }
    }

    async fn edit_office_file(
        &self,
        library: &Library<'_>,
        id: &str,
        action: Office,
        args: &Value,
    ) -> Result<Value, String> {
        let ops = list(args, "ops")?;
        let command = match action {
            Office::DocsEdit => OfficeCommand::DocsEdit { ops },
            Office::SheetsEdit => OfficeCommand::SheetsEdit { ops },
            _ => OfficeCommand::SlidesEdit { ops },
        };
        let copy_name = Some(str_field(args, "copyName"))
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        let edit = |info: FileInfo, bytes: Vec<u8>| {
            let (command, copy_name) = (command.clone(), copy_name.clone());
            let author = author_of(library.config);
            async move {
                let worked = work(&info, bytes, author, copy_name, command).await?;
                let (kept, copy) = match worked.file {
                    Some((bytes, None)) => (Some(bytes), None),
                    Some((bytes, Some(name))) => (None, Some((name, bytes))),
                    None => (None, None),
                };
                Ok((kept, (worked.result, copy)))
            }
        };
        let read_from = args["baseVersion"].as_u64();
        let (kept, (result, copy)) = library.change(id, read_from, edit).await?;
        let mut out = match copy {
            // One in a format Misty can't write is left as it is, with the change in a new file beside it.
            Some((name, bytes)) => {
                self.save_copy(library, &kept, &name, mime_of(&name), &bytes)
                    .await?
            }
            None => kept.shown(),
        };
        out["changed"] = json!(result.changed);
        out["data"] = result.data;
        if result.changed && result.converted_copy.is_none() {
            out["undo"] = json!("library_version_restore with the version before this one.");
        }
        Ok(out)
    }

    async fn picture_of(
        &self,
        library: &Library<'_>,
        id: &str,
        action: Office,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        let info = library.info(id).await?;
        let bytes = library.bytes(id, info.version).await?;
        for width in WIDTHS {
            let command = if action == Office::DocsRender {
                OfficeCommand::DocsRenderPage {
                    // The first page is 1, as people count them.
                    page_index: index(args, "page").saturating_sub(1),
                    width_px: Some(width),
                }
            } else {
                OfficeCommand::SlidesRenderSlide {
                    slide_index: index(args, "slideIndex"),
                    width_px: Some(width),
                }
            };
            let author = author_of(library.config);
            let drawn = work(&info, bytes.clone(), author, None, command)
                .await?
                .result;
            let picture = drawn.binary_output.ok_or("That couldn't be drawn.")?;
            let data_base64 = base64::engine::general_purpose::STANDARD.encode(&picture);
            if data_base64.len() > crate::host::remote::app_calls::MOST_PICTURE_BASE64 {
                continue;
            }
            let mut out = info.shown();
            out["data"] = drawn.data;
            let mime_type = drawn.mime_type.unwrap_or_else(|| "image/png".to_owned());
            let picture = ImageAttachment {
                data_base64,
                mime_type,
            };
            return Ok(DispatchOutput::with_images(out, vec![picture]));
        }
        Err("That page is too large for a picture.".into())
    }

    /// As text it comes back at once. Anything else is saved in the Library, since an agent can't use its bytes.
    async fn export_document(
        &self,
        library: &Library<'_>,
        id: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let name = str_field(args, "saveName");
        let format = match (str_field(args, "format"), name.rsplit_once('.')) {
            ("", Some((_, ending))) if EXPORTS.contains(&&*ending.to_ascii_lowercase()) => {
                ending.to_ascii_lowercase()
            }
            ("", _) => "md".to_owned(),
            (format, _) => format.to_ascii_lowercase(),
        };
        let info = library.info(id).await?;
        let bytes = library.bytes(id, info.version).await?;
        let command = OfficeCommand::DocsExport {
            format: format.clone(),
        };
        let author = author_of(library.config);
        let made = work(&info, bytes, author, None, command).await?.result;
        let made = made.binary_output.ok_or("That couldn't be exported.")?;
        if !name.is_empty() {
            let ending = format!(".{format}");
            let name = if name.to_ascii_lowercase().ends_with(&ending) {
                name.to_owned()
            } else {
                format!("{name}{ending}")
            };
            let mut saved = self
                .save_copy(library, &info, &name, mime_of(&name), &made)
                .await?;
            saved["format"] = json!(format);
            return Ok(saved);
        }
        match String::from_utf8(made) {
            Ok(text) if !text.contains('\0') => {
                let cut: String = text.chars().take(MOST_TEXT).collect();
                let mut out = json!({ "id": info.id, "format": format, "text": cut });
                if cut.len() < text.len() {
                    out["cut"] = json!(format!("Only the first {MOST_TEXT} characters are here."));
                }
                Ok(out)
            }
            _ => Err(format!(
                "A {format} file isn't text. Give `saveName` to save it in the Library."
            )),
        }
    }
}
