//! The operations that are made for other devices, or that answer them differently from the person's
//! own windows. Those that are the same for both are in `registered_ops.rs`, and say there that
//! they serve other devices too. Nothing here deletes for good.
use std::{
    collections::HashMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    time::Duration,
};

use ::files::{
    ops::{Caller, Callers, Kind, Op, OpContext},
    register_op, Access,
};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    agents::Admits,
    expected::Expected,
    receive::{check_room, ReceiveJob},
    send::{item_at, Item, SendJob},
    work::{self, JobView, Turn, Whose},
};
use crate::files::{
    asked_path, asked_paths,
    entry::FileEntry,
    failed, files_gate,
    info::{FileHead, FolderSize},
    listing::{io_text, list_folder, sort_entries},
    transfer::{Resolution, TransferJob, TransferOp},
};

const MOST_ENTRIES: usize = 20_000;
/// An answer over 1.5 MB isn't passed on, so a list ends well before that.
pub(super) const MOST_LIST_BYTES: usize = 1_200_000;
const MOST_HEAD: u64 = 256 * 1024;
const MOST_THUMBNAIL: usize = 64 * 1024;
const MOST_FOUND: usize = 500;
const LONGEST_COUNT: Duration = Duration::from_secs(45);

macro_rules! peer_op {
    ($ty:ident, $name:literal, $kind:ident, $input:ty, $output:ty, |$i:pat_param, $cx:pat_param| $body:expr) => {
        struct $ty;

        impl Op for $ty {
            const NAME: &'static str = $name;
            const KIND: Kind = Kind::$kind;
            const CALLERS: Callers = Callers::PEER;
            type Input = $input;
            type Output = $output;

            fn call($i: $input, $cx: &OpContext) -> Result<$output, String> {
                $body
            }
        }

        register_op!($ty);
    };
}
pub(super) use peer_op;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Conflict {
    Skip,
    KeepBoth,
    Replace,
}

impl From<Conflict> for Resolution {
    fn from(conflict: Conflict) -> Self {
        match conflict {
            Conflict::Skip => Self::Skip,
            Conflict::KeepBoth => Self::KeepBoth,
            Conflict::Replace => Self::Replace,
        }
    }
}

impl From<Resolution> for Conflict {
    fn from(answer: Resolution) -> Self {
        match answer {
            Resolution::Skip => Self::Skip,
            Resolution::KeepBoth => Self::KeepBoth,
            Resolution::Replace => Self::Replace,
        }
    }
}

/// What says later whether the agent a request is for may still use a place. None for the person.
fn admits(cx: &OpContext) -> Result<Option<Admits>, String> {
    match &cx.caller {
        Caller::Peer {
            agent: Some(agent), ..
        } => Ok(Some(super::agents::admits(&store()?, agent))),
        _ => Ok(None),
    }
}

pub(super) fn whose(cx: &OpContext, places: Vec<PathBuf>) -> Whose {
    let agent = match &cx.caller {
        Caller::Peer { agent, .. } => agent.clone(),
        _ => None,
    };
    Whose {
        device: Some(cx.caller.window().to_owned()),
        agent,
        places,
        since: Turn::since(),
    }
}

#[derive(Deserialize)]
struct Nothing {}

#[derive(Serialize)]
struct Place {
    name: String,
    path: String,
    kind: &'static str,
}

#[derive(Serialize)]
struct Hello {
    name: String,
    platform: &'static str,
    home: String,
    places: Vec<Place>,
}

fn hello() -> Result<Hello, String> {
    let home = dirs::home_dir().ok_or("This computer has no home folder for you.")?;
    let known = [
        (Some(home.clone()), "home"),
        (dirs::desktop_dir(), "desktop"),
        (dirs::document_dir(), "documents"),
        (dirs::download_dir(), "downloads"),
        (
            cfg!(target_os = "macos").then(|| "/Applications".into()),
            "applications",
        ),
    ];
    let mut places: Vec<Place> = known
        .into_iter()
        .filter_map(|(path, kind)| {
            let path = path?;
            Some(Place {
                name: crate::files::display_name(&path),
                path: path.display().to_string(),
                kind,
            })
        })
        .collect();
    places.extend(
        crate::files::places::drives()
            .into_iter()
            .map(|drive| Place {
                name: drive.name,
                path: drive.path,
                kind: "drive",
            }),
    );
    Ok(Hello {
        name: crate::server_api::device::computer_name(),
        platform: std::env::consts::OS,
        home: home.display().to_string(),
        places,
    })
}

peer_op!(
    SayHello,
    "files.hello",
    Query,
    Nothing,
    Hello,
    |_, _| hello()
);

#[derive(Deserialize)]
struct ListInput {
    path: String,
    #[serde(default)]
    hidden: bool,
}

#[derive(Serialize)]
struct PeerListing {
    path: String,
    entries: Vec<FileEntry>,
    truncated: bool,
}

pub(super) fn cut(
    mut entries: Vec<FileEntry>,
    most: usize,
    bytes: usize,
) -> (Vec<FileEntry>, bool) {
    let size = |entry: &FileEntry| serde_json::to_string(entry).map_or(0, |text| text.len() + 1);
    if entries.len() <= most && entries.iter().map(size).sum::<usize>() <= bytes {
        return (entries, false);
    }
    // What is left out should be the end of the list, not what the disk happened to say last.
    sort_entries(&mut entries);
    let mut total = 0;
    let fits = entries
        .iter()
        .take(most)
        .take_while(|entry| {
            total += size(entry);
            total <= bytes
        })
        .count();
    entries.truncate(fits);
    (entries, true)
}

peer_op!(
    List,
    "files.list",
    Query,
    ListInput,
    PeerListing,
    |input, _| {
        let dir = asked_path(&input.path)?;
        let entries =
            list_folder(&dir, input.hidden).map_err(|error| failed(&dir, io_text(&error)))?;
        let (entries, truncated) = cut(entries, MOST_ENTRIES, MOST_LIST_BYTES);
        Ok(PeerListing {
            path: input.path,
            entries,
            truncated,
        })
    }
);

#[derive(Deserialize)]
struct HeadInput {
    path: String,
    limit: u64,
}

peer_op!(
    ReadHead,
    "files.read_head",
    Query,
    HeadInput,
    FileHead,
    |input, _| {
        crate::files::info::read_head(&asked_path(&input.path)?, input.limit.min(MOST_HEAD))
    }
);

#[derive(Deserialize)]
struct PathInput {
    path: String,
}

peer_op!(
    Size,
    "files.folder_size",
    Query,
    PathInput,
    FolderSize,
    |input, _| {
        let path = asked_path(&input.path)?;
        let started = std::time::Instant::now();
        let late = || started.elapsed() > LONGEST_COUNT || !::files::disk::files_allowed();
        ::files::disk::walk::tree_size_checked(&path, ::files::disk::WalkFor::Files, &late)
            .map(|(bytes, items)| FolderSize {
                bytes,
                items: items.saturating_sub(1),
            })
            .map_err(|error| {
                if started.elapsed() > LONGEST_COUNT {
                    failed(&path, "It is too large to count in time.")
                } else {
                    failed(&path, io_text(&error))
                }
            })
    }
);

#[derive(Deserialize)]
struct ThumbnailInput {
    path: String,
    size: u32,
}

#[derive(Serialize)]
struct Thumbnail {
    mime: &'static str,
    data: String,
}

/// The largest picture up to `size` that is still small enough to send.
pub(super) fn small_enough(
    size: u32,
    make: &dyn Fn(u32) -> Option<(Vec<u8>, &'static str)>,
) -> Option<(Vec<u8>, &'static str)> {
    let mut size = size.clamp(16, 1024);
    while size >= 16 {
        let (bytes, mime) = make(size)?;
        if bytes.len().div_ceil(3) * 4 <= MOST_THUMBNAIL {
            return Some((bytes, mime));
        }
        size /= 2;
    }
    None
}

peer_op!(
    MakeThumbnail,
    "files.thumbnail",
    Query,
    ThumbnailInput,
    Option<Thumbnail>,
    |input, _| {
        let path = asked_path(&input.path)?;
        files_gate::stat(&path).map_err(|error| failed(&path, io_text(&error)))?;
        let made = small_enough(input.size, &|size| {
            crate::files::protocol::thumbnail_of(crate::files::app().ok(), &path, size)
        });
        Ok(made.map(|(bytes, mime)| Thumbnail {
            mime,
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        }))
    }
);

#[derive(Deserialize)]
struct FindInput {
    query: String,
    #[serde(default)]
    path: Option<String>,
    limit: usize,
}

#[derive(Serialize)]
struct Found {
    items: Vec<FileEntry>,
    state: crate::files::search::IndexState,
}

peer_op!(Find, "files.find", Query, FindInput, Found, |input, _| {
    let scope = input.path.as_deref().map(asked_path).transpose()?;
    let (items, state) =
        crate::files::search::find(&input.query, scope, input.limit.clamp(1, MOST_FOUND))?;
    Ok(Found { items, state })
});

#[derive(Deserialize)]
struct TransferInput {
    paths: Vec<String>,
    into: String,
    #[serde(rename = "move")]
    moves: bool,
    conflict: Conflict,
}

#[derive(Serialize)]
struct Started {
    job: String,
}

fn started(ids: Vec<jobs::JobId>) -> Started {
    Started {
        job: ids.first().map(ToString::to_string).unwrap_or_default(),
    }
}

/// A job for each path, in their order.
#[derive(Serialize)]
struct EachStarted {
    jobs: Vec<String>,
}

peer_op!(
    Transfer,
    "files.transfer",
    Action,
    TransferInput,
    EachStarted,
    |input, cx| {
        let sources = asked_paths(&input.paths)?;
        let dir = asked_path(&input.into)?;
        files_gate::dir(&dir, Access::Write).map_err(|error| failed(&dir, io_text(&error)))?;
        let op = if input.moves {
            TransferOp::Move
        } else {
            TransferOp::Copy
        };
        let device = cx.caller.window();
        let mut places = sources.clone();
        places.extend(
            sources
                .iter()
                .filter_map(|source| Some(dir.join(source.file_name()?))),
        );
        // One each, so that it is always known which copy belongs to which item.
        let each = sources
            .into_iter()
            .map(|source| {
                let answer = Resolution::from(input.conflict);
                let answers = HashMap::from([(source.display().to_string(), answer)]);
                TransferJob::new(op, device, vec![source], dir.clone(), answers)
            })
            .collect::<Vec<_>>();
        let ids = work::begin(whose(cx, places), each)?;
        Ok(EachStarted {
            jobs: ids.iter().map(ToString::to_string).collect(),
        })
    }
);

#[derive(Deserialize)]
struct IdsInput {
    ids: Vec<String>,
}

peer_op!(
    ListJobs,
    "files.jobs",
    Query,
    IdsInput,
    Vec<JobView>,
    |input, _| {
        let mut found = Vec::new();
        for id in &input.ids {
            found.extend(work::row(id)?.map(work::view));
        }
        Ok(found)
    }
);

peer_op!(
    StopJob,
    "files.job_stop",
    Action,
    IdsInput,
    serde_json::Value,
    |input, _| {
        let mut problem = None;
        for id in &input.ids {
            if let Some(row) = work::row(id)? {
                // One that can't be stopped doesn't keep the rest going.
                if let Err(error) = crate::background::jobs()?.cancel(row.id) {
                    problem.get_or_insert(error.to_string());
                }
            }
        }
        problem.map_or(Ok(json!({})), Err)
    }
);

#[derive(Deserialize)]
struct SendInput {
    transfer: String,
    path: String,
}

/// Its job is named too, so that the device that asked can say why it went wrong.
#[derive(Serialize)]
struct Sending {
    #[serde(flatten)]
    item: Item,
    job: String,
}

peer_op!(
    Send,
    "files.send",
    Action,
    SendInput,
    Sending,
    |input, cx| {
        let path = asked_path(&input.path)?;
        let server = crate::server_api::active()?;
        crate::server_api::Parts::new(server.clone(), &input.transfer)?;
        let (item, real) = item_at(&path)?;
        let places = vec![path, real.clone()];
        let job = SendJob::new(server, &input.transfer, real, &item, admits(cx)?);
        let ids = work::begin(whose(cx, places), vec![job])?;
        Ok(Sending {
            item,
            job: started(ids).job,
        })
    }
);

#[derive(Serialize, Deserialize)]
pub(super) struct ReceiveInput {
    pub(super) transfer: String,
    pub(super) into: String,
    pub(super) name: String,
    pub(super) folder: bool,
    pub(super) size: u64,
    #[serde(default)]
    pub(super) modified_ms: i64,
    pub(super) conflict: Conflict,
    /// What the file it replaces should still be. Without it, whatever is there is replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) expected: Option<Expected>,
}

pub(super) fn receive(
    input: ReceiveInput,
    server: crate::server_api::Server,
    agent: Option<Admits>,
) -> Result<ReceiveJob, String> {
    crate::files::ops::valid_name(&input.name)?;
    // A name of Misty's own making is never the final one.
    if ::files::disk::is_held(OsStr::new(&input.name)) {
        return Err("Choose a different name.".into());
    }
    let into = asked_path(&input.into)?;
    crate::server_api::Parts::new(server.clone(), &input.transfer)?;
    let target =
        files_gate::dir(&into, Access::Write).map_err(|error| failed(&into, io_text(&error)))?;
    if let Some(expected) = &input.expected {
        if input.folder || input.conflict != Conflict::Replace {
            return Err("Only a file that is replaced can be expected to be the same.".into());
        }
        // The one that counts is made again right before the new file takes its place.
        expected
            .check(&target, OsStr::new(&input.name), &input.name)
            .map_err(|error| error.to_string())?;
    }
    check_room(&target, &input.name, input.size)?;
    Ok(ReceiveJob {
        transfer: input.transfer,
        into,
        name: input.name,
        folder: input.folder,
        size: input.size,
        modified_ms: input.modified_ms,
        conflict: input.conflict.into(),
        expected: input.expected,
        for_agent: agent.is_some(),
        server: Some(server),
        quiet: None,
        admits: agent,
        #[cfg(test)]
        room: None,
        #[cfg(test)]
        before_landing: None,
    })
}

peer_op!(
    Receive,
    "files.receive",
    Action,
    ReceiveInput,
    Started,
    |input, cx| {
        let job = receive(input, crate::server_api::active()?, admits(cx)?)?;
        let places = vec![job.into.join(&job.name)];
        work::begin(whose(cx, places), vec![job]).map(started)
    }
);

#[derive(Deserialize)]
struct AllowAgentInput {
    agent: String,
    root: String,
    #[serde(default)]
    change: bool,
}

fn store() -> Result<storage::store::Store, String> {
    Turn::store()
        .or_else(crate::server_api::store)
        .ok_or_else(|| "Misty is still opening there.".to_owned())
}

peer_op!(
    AllowAgent,
    "files.allow_agent",
    Action,
    AllowAgentInput,
    serde_json::Value,
    |input, _| {
        let root = asked_path(&input.root)?;
        let lent = super::agents::lend(&store()?, &input.agent, &root, input.change)?;
        Ok(json!({ "root": lent }))
    }
);

#[derive(Deserialize)]
struct ForgetAgentInput {
    agent: String,
    /// One folder, or all of them.
    #[serde(default)]
    root: Option<String>,
}

peer_op!(
    ForgetAgent,
    "files.forget_agent",
    Action,
    ForgetAgentInput,
    serde_json::Value,
    |input, _| {
        let root = input.root.as_deref().map(asked_path).transpose()?;
        super::agents::take_back(&store()?, &input.agent, root.as_deref().map(Path::new))?;
        Ok(json!({}))
    }
);
