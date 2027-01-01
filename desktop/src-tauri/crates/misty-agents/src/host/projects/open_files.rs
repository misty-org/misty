//! The files a run opens on this computer. A chat works in the folders it was given, and a Bot's job in its own
//! folder: it may read there and in the projects on its signed card, and change only its clean copy. What the tools do
//! is in `misty_core::files::agent_files`, through handles that are checked when they are opened, under the rule made here.

use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use misty_core::files::agent_files::{
    self, display_name, failed, may_leave, relocate, wants, Want,
};
use misty_core::files::agent_names::{inside, protected, THEIRS};
use misty_core::files::disk::walk::remove_tree_checked;
use misty_core::files::disk::{
    check_agent, gated, may_agent_open, with_agent_rule, AgentRule, WalkFor,
};
use misty_core::files::Access;
use serde_json::{json, Value};

/// Where a Bot's job keeps what it put in the trash.
const JOB_TRASH: &str = ".trash";
const NO_FOLDER: &str = "No authorized folder is bound to this run.";
const MISTYS_OWN: &str = "That is Misty's own part of this job, which no tool opens.";
const OUTSIDE_CHAT: &str = "That is outside this chat's folders.";
const OUTSIDE_JOB: &str = "Path is outside this Bot job's scratch folder and allowed projects.";
const ONLY_THE_COPY: &str =
    "Bots may only write or edit files inside this job's clean copy (`repo`), never in the \
    owner's original project folder.";
const ONLY_TO_TRASH: &str =
    "That is outside this chat's folders, where files_trash can move it to the Trash.";
const NO_COPY_YET: &str =
    "No clean project copy is prepared yet. Bots never edit the owner's original project folder.";
const PREPARE_FIRST: &str = " Prepare this job's clean copy with command_clone_prepare first.";
const WHOLE_FOLDER: &str = "That is the whole folder this run works in, so it stays where it is.";

/// The folders of one run, as they really are on the disk.
#[derive(Debug, Clone)]
pub(crate) struct RunFolders {
    /// A Bot's job folder. None for a chat.
    job: Option<PathBuf>,
    is_chat: bool,
    /// Whether the run has the tool that makes a Bot's copy of a project.
    makes_copies: bool,
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
}

/// Where a path a run named is.
#[derive(Debug, PartialEq, Eq)]
enum Place {
    Here(PathBuf),
    Outside,
}

/// How far a files tool got.
#[derive(Debug)]
pub(crate) enum Went {
    Done(Value),
    /// The call names a place outside the chat's folders, so the person has to be asked. Its paths are written out.
    Outside(Value),
}

fn real_folders(paths: &[String]) -> impl Iterator<Item = PathBuf> + '_ {
    paths
        .iter()
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .filter(|path| path.is_dir())
}

/// Which of the paths a tool takes it is going to change.
fn access_of(tool: &str, field: &str) -> Access {
    let changes = matches!(
        tool,
        "files.write"
            | "files.edit"
            | "files.trash"
            | "files.delete"
            | "files.create_folder"
            | "files.rename"
            | "files.restore"
    );
    match field {
        "from" | "to" => Access::Write,
        "path" if changes => Access::Write,
        _ => Access::Read,
    }
}

/// The folder a tool looks in. Left out, it is the run's own.
fn looks_in(tool: &str) -> Option<&'static str> {
    match tool {
        "files.list" | "files.glob" | "files.grep" => Some("path"),
        "files.search" | "files.search_content" => Some("folder"),
        _ => None,
    }
}

impl RunFolders {
    pub(crate) fn of_chat(folders: &[String]) -> Self {
        let read: Vec<PathBuf> = real_folders(folders).collect();
        Self {
            job: None,
            is_chat: true,
            makes_copies: false,
            write: read.clone(),
            read,
        }
    }

    pub(crate) fn of_job(job: Option<&Path>, projects: &[String], makes_copies: bool) -> Self {
        let job = job.map(|job| std::fs::canonicalize(job).unwrap_or_else(|_| job.to_path_buf()));
        let copy = job.as_ref().map(|job| job.join("repo"));
        Self {
            read: job.iter().cloned().chain(real_folders(projects)).collect(),
            write: copy.into_iter().filter(|copy| copy.is_dir()).collect(),
            job,
            is_chat: false,
            makes_copies,
        }
    }

    /// The run's own folders among Misty's data, which is otherwise closed to agents.
    fn own(&self) -> Vec<PathBuf> {
        if let Some(job) = &self.job {
            return vec![job.clone()];
        }
        let misty = misty_core::files::paths::misty_root_dir()
            .and_then(|root| std::fs::canonicalize(root).ok());
        let Some(misty) = misty else {
            return Vec::new();
        };
        self.read
            .iter()
            .filter(|folder| inside(folder, &misty) && !inside(&misty, folder))
            .cloned()
            .collect()
    }

    fn is_mistys_own(&self, real: &Path) -> bool {
        self.job
            .as_ref()
            .and_then(|job| real.strip_prefix(job).ok()?.components().next())
            .and_then(|first| first.as_os_str().to_str())
            .is_some_and(crate::host::projects::job_copy::is_mistys_own)
    }

    fn holds(&self, real: &Path, access: Access) -> bool {
        let folders = match access {
            Access::Read => &self.read,
            Access::Write => &self.write,
        };
        folders.iter().any(|folder| inside(real, folder))
    }

    fn outside(&self, access: Access) -> &'static str {
        match access {
            _ if self.is_chat => OUTSIDE_CHAT,
            Access::Read => OUTSIDE_JOB,
            Access::Write => ONLY_THE_COPY,
        }
    }

    fn not_here(&self, access: Access) -> String {
        if self.is_chat || access == Access::Read || !self.write.is_empty() {
            return self.outside(access).into();
        }
        format!(
            "{NO_COPY_YET}{}",
            if self.makes_copies { PREPARE_FIRST } else { "" }
        )
    }

    /// Why a place is closed to this run, when it is. Asked for whatever is really opened.
    fn shut(&self, real: &Path, access: Access) -> Option<&'static str> {
        if access == Access::Write && protected(real).is_some() {
            return Some(THEIRS);
        }
        if self.is_mistys_own(real) {
            return Some(MISTYS_OWN);
        }
        (!self.holds(real, access)).then(|| self.outside(access))
    }

    fn within<T>(&self, work: impl FnOnce() -> T) -> T {
        let folders = self.clone();
        let rule = AgentRule {
            own: self.own(),
            shut: Some(Rc::new(move |real, access| folders.shut(real, access))),
        };
        with_agent_rule(rule, work)
    }

    /// A path a run named, written out in full.
    fn full(&self, raw: &str, access: Access) -> Result<PathBuf, String> {
        let raw = raw.trim();
        let asked = Path::new(raw);
        if asked
            .components()
            .any(|part| matches!(part, Component::ParentDir))
        {
            return Err("Parent directory traversal ('..') is refused.".into());
        }
        if raw == "~" || raw.starts_with("~/") {
            return Err("Write the path out in full instead of starting it with ~.".into());
        }
        if self.read.is_empty() && !(self.is_chat && asked.is_absolute()) {
            return Err(NO_FOLDER.into());
        }
        if asked.is_absolute() {
            return Ok(asked.to_path_buf());
        }
        let asked: PathBuf = asked
            .components()
            .filter(|part| matches!(part, Component::Normal(_)))
            .collect();
        let start = match (&self.job, self.read.as_slice()) {
            (Some(_), _) if access == Access::Write => match self.write.first() {
                Some(copy) => copy.clone(),
                None => return Err(self.not_here(access)),
            },
            (Some(job), _) => ["repo", "work"]
                .map(|folder| job.join(folder))
                .into_iter()
                .find(|folder| folder.join(&asked).exists())
                .unwrap_or_else(|| job.clone()),
            (None, [only]) => only.clone(),
            _ => return Err("Provide an absolute path inside an authorized folder.".into()),
        };
        // The folder itself is written without a slash at its end.
        Ok(if asked.as_os_str().is_empty() {
            start
        } else {
            start.join(asked)
        })
    }

    /// Finds out where a path leads, and refuses what no answer of the person's opens. Asked under this run's rule.
    fn place(&self, want: &Want) -> Result<Place, String> {
        let real = want.real()?;
        if self.is_mistys_own(&real) {
            return Err(MISTYS_OWN.into());
        }
        if self.holds(&real, want.access) {
            if want.whole && self.write.contains(&real) && want.access == Access::Write {
                return Err(WHOLE_FOLDER.into());
            }
            may_agent_open(&real, want.access).map_err(|why| failed(&real, &why))?;
            return Ok(Place::Here(real));
        }
        if self.is_chat {
            check_agent(&real, Access::Read).map_err(|why| failed(&real, &why))?;
            if want.access == Access::Write && protected(&real).is_some() {
                return Err(format!("{}: {THEIRS}", display_name(&real)));
            }
        }
        Ok(Place::Outside)
    }

    fn here(&self, want: &Want) -> Result<PathBuf, String> {
        match self.place(want)? {
            Place::Here(real) => Ok(real),
            Place::Outside => Err(self.not_here(want.access)),
        }
    }

    /// The real path of what a tool other than the files tools opens in the run's folders.
    pub(crate) fn resolve(&self, raw: &str, access: Access) -> Result<PathBuf, String> {
        if access == Access::Write && raw.trim().is_empty() {
            return Err("Missing file path.".into());
        }
        let asked = self.full(raw, access)?;
        let real = self.within(|| self.here(&Want::one(asked, access)))?;
        if access == Access::Write && self.write.contains(&real) {
            return Err(WHOLE_FOLDER.into());
        }
        Ok(real)
    }

    /// What a file in the run's folders holds, for a tool that sends it on, and the file's name.
    pub(crate) fn read_bytes(&self, raw: &str, most: usize) -> Result<(Vec<u8>, String), String> {
        let asked = self.full(raw, Access::Read)?;
        self.within(|| {
            let real = self.here(&Want::one(asked, Access::Read))?;
            Ok((
                agent_files::read_bytes(&real, most as u64)?,
                display_name(&real),
            ))
        })
    }

    /// A files call with every path written out in full, so it means the same to the app.
    pub(crate) fn written_out(&self, tool: &str, args: &Value) -> Result<Value, String> {
        let mut args = args.clone();
        let Some(fields) = args.as_object_mut() else {
            return Ok(args);
        };
        if let Some(field) = looks_in(tool) {
            let named = fields.get(field).and_then(Value::as_str);
            if named.is_none_or(|path| path.trim().is_empty()) {
                fields.insert(field.to_owned(), json!("."));
            }
        }
        for field in ["path", "folder", "from", "to"] {
            let named = fields.get(field).and_then(Value::as_str);
            if let Some(path) = named.filter(|path| !path.trim().is_empty()) {
                let full = self.full(path, access_of(tool, field))?;
                fields.insert(field.to_owned(), json!(full.to_string_lossy()));
            }
        }
        if let Some(paths) = fields.get("paths").and_then(Value::as_array) {
            let full = paths
                .iter()
                .filter_map(Value::as_str)
                .filter(|path| !path.trim().is_empty())
                .map(|path| {
                    let full = self.full(path, access_of(tool, "paths"))?;
                    Ok(json!(full.to_string_lossy()))
                })
                .collect::<Result<Vec<Value>, String>>()?;
            fields.insert("paths".to_owned(), json!(full));
        }
        Ok(args)
    }

    /// Runs a files tool when all it touches is in the run's folders. Nothing is done when some of it isn't.
    pub(crate) fn run(&self, tool: &str, args: &Value) -> Result<Went, String> {
        let args = self.written_out(tool, args)?;
        let deletes = tool == "files.delete";
        self.within(|| {
            let mut away = None;
            // Deleting touches what moving to the Trash does.
            for want in wants(if deletes { "files.trash" } else { tool }, &args) {
                if self.place(&want)? == Place::Outside {
                    away = Some(want.access);
                }
            }
            if let Some(access) = away {
                return if self.is_chat && deletes {
                    Err(ONLY_TO_TRASH.to_owned())
                } else if self.is_chat {
                    Ok(Went::Outside(args.clone()))
                } else {
                    Err(self.not_here(access))
                };
            }
            let find = |want: &Want| self.here(want);
            if deletes || tool == "files.trash" {
                return self.trash(&args, deletes).map(Went::Done);
            }
            // What a Bot changes is in its own copy, whose Git keeps the earlier versions.
            agent_files::run(tool, &args, &find, self.is_chat).map(Went::Done)
        })
    }

    /// Puts an item in the trash, or deletes it for good.
    fn trash(&self, args: &Value, for_good: bool) -> Result<Value, String> {
        let path = agent_files::text(args, "path")?;
        let path = self.here(&Want::all_of(path, Access::Write))?;
        // Opened and looked at first, since the Trash takes a path.
        gated::parent_for(&path, Access::Write, WalkFor::Agent)
            .and_then(|(folder, name)| folder.metadata(&name))
            .map_err(|why| failed(&path, &why))?;
        may_leave(&path, None)?;
        if for_good {
            remove_tree_checked(&path, WalkFor::Agent, &mut |_| true)
                .map_err(|why| failed(&path, &why))?;
            return Ok(json!({ "deleted": path.to_string_lossy() }));
        }
        let Some(job) = &self.job else {
            to_system_trash(&path)?;
            return Ok(json!({
                "trashed": path.to_string_lossy(),
                "note": "It is in the Trash, where the person puts it back or deletes it.",
            }));
        };
        let trash = job.join(JOB_TRASH);
        std::fs::create_dir_all(&trash).map_err(|why| failed(&trash, &why))?;
        let kept = trash.join(format!(
            "{}-{}",
            misty_core::clock::now_ms_u64(),
            display_name(&path)
        ));
        let mut with_trash = self.clone();
        with_trash.write.push(trash);
        with_trash.within(|| relocate(&path, &kept))?;
        Ok(json!({
            "trashed": path.to_string_lossy(),
            "trash_path": kept.to_string_lossy(),
        }))
    }
}

#[cfg(not(test))]
fn to_system_trash(path: &Path) -> Result<(), String> {
    misty_core::project::file_ops::move_to_trash(path).map_err(|why| {
        format!(
            "{} couldn't be moved to the Trash: {why}",
            display_name(path)
        )
    })
}

/// Tests never touch the person's own Trash.
#[cfg(test)]
fn pretend_trash() -> PathBuf {
    std::env::temp_dir().join(format!("misty-test-trash-{}", std::process::id()))
}

#[cfg(test)]
fn to_system_trash(path: &Path) -> Result<(), String> {
    let trash = pretend_trash();
    std::fs::create_dir_all(&trash).unwrap();
    std::fs::rename(path, trash.join(path.file_name().unwrap())).map_err(|why| why.to_string())
}

#[cfg(all(test, unix))]
#[path = "open_files_tests.rs"]
mod tests;
