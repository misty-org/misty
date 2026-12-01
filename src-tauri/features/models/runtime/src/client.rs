//! The app's side of `misty-models`: it starts the helper confined to the model's folder (on macOS
//! with Seatbelt, no network, reading only that folder, the helper itself and the system's
//! libraries), opens the model there, and asks one thing at a time. A picture is read here and sent
//! in the request, since the helper can't read anything outside the model's folder. If the helper
//! stops, the next call starts it again.

use std::collections::BTreeMap;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

use crate::protocol::{self, bytes_to_floats, bytes_to_vectors, Answer, Reply, Request};
use crate::{reason, Recipe};

pub type Locate = fn() -> Result<PathBuf, String>;

static LOCATE: OnceLock<Locate> = OnceLock::new();

pub fn use_helper(locate: Locate) {
    let _ = LOCATE.set(locate);
}

#[cfg(target_os = "macos")]
const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

#[cfg(target_os = "macos")]
const PROFILE: &str = r#"
(version 1)
(deny default)
(allow process-exec (literal (param "TOOL")))
(allow file-read* (literal (param "TOOL")) (subpath (param "MODELS"))
  (subpath "/System/Library") (subpath "/usr/lib")
  (subpath "/System/Volumes/Preboot/Cryptexes/OS/System/Library")
  (subpath "/System/Volumes/Preboot/Cryptexes/OS/usr/lib")
  (subpath "/usr/share") (subpath "/private/var/db/timezone") (literal "/private/etc/localtime")
  (literal "/") (literal "/dev/null") (literal "/dev/random") (literal "/dev/urandom"))
(allow mach-lookup (global-name "com.apple.cfprefsd.daemon") (global-name "com.apple.cfprefsd.agent"))
(allow sysctl-read)
(allow file-read-metadata)
"#;

#[allow(
    clippy::disallowed_methods,
    reason = "the model's folder is Misty's own download, and the sandbox needs its real path"
)]
fn real_folder(dir: &Path) -> Result<PathBuf, String> {
    let real = std::fs::canonicalize(dir).map_err(|_| reason("model"))?;
    std::fs::metadata(&real)
        .ok()
        .filter(|metadata| metadata.is_dir())
        .map(|_| real)
        .ok_or_else(|| reason("model"))
}

#[allow(
    clippy::disallowed_methods,
    reason = "the caller checks the picture against what's granted before handing its path here"
)]
fn read_picture(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|_| reason("picture"))?;
    if bytes.is_empty() || bytes.len() > protocol::MOST_FRAME_BYTES {
        return Err(reason("picture"));
    }
    Ok(bytes)
}

#[cfg(target_os = "macos")]
fn confined(program: &Path, models: &Path) -> Result<Command, String> {
    let mut command = Command::new(SANDBOX_EXEC);
    command.arg("-p").arg(PROFILE);
    for (name, value) in [("TOOL", program), ("MODELS", models)] {
        let mut define = std::ffi::OsString::from(format!("{name}="));
        define.push(value.as_os_str());
        command.arg("-D").arg(define);
    }
    command.arg(program).env_clear().current_dir(models);
    Ok(command)
}

#[cfg(not(target_os = "macos"))]
fn confined(program: &Path, models: &Path) -> Result<Command, String> {
    let mut command = Command::new(program);
    command.current_dir(models);
    Ok(command)
}

type Answered = (Result<Answer, String>, Vec<u8>);

struct Running {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Running {
    fn spawn(models: &Path) -> Result<Self, String> {
        let locate = LOCATE.get().ok_or_else(|| reason("missing"))?;
        let program = locate()?;
        let mut command = confined(&program, models)?;
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = command.spawn().map_err(|_| reason("failed"))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(reason("failed"));
        };
        Ok(Self {
            child,
            input,
            output: BufReader::new(output),
        })
    }

    fn call(&mut self, request: &Request, payload: &[u8]) -> Option<Answered> {
        let frame = protocol::encode(request, payload).ok()?;
        self.input.write_all(&frame).ok()?;
        self.input.flush().ok()?;
        let (reply, bytes) = protocol::read_frame::<Reply>(&mut self.output).ok()??;
        Some((reply.answer, bytes))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct ModelsClient {
    dir: PathBuf,
    recipe: Recipe,
    files: BTreeMap<String, String>,
    running: Option<Running>,
}

impl ModelsClient {
    pub fn start(
        dir: &Path,
        recipe: &Recipe,
        files: &BTreeMap<String, String>,
    ) -> Result<Self, String> {
        if let Some(problem) = recipe.problem() {
            return Err(reason(problem));
        }
        let mut client = Self {
            dir: real_folder(dir)?,
            recipe: recipe.clone(),
            files: files.clone(),
            running: None,
        };
        client.running()?;
        Ok(client)
    }

    fn open(&self) -> Result<Running, String> {
        let mut running = Running::spawn(&self.dir)?;
        let open = Request::Open {
            recipe: self.recipe.clone(),
            dir: self.dir.clone(),
            files: self.files.clone(),
        };
        match running.call(&open, &[]) {
            Some((Ok(Answer::Opened), _)) => Ok(running),
            Some((Err(error), _)) => Err(error),
            _ => Err(reason("model")),
        }
    }

    fn running(&mut self) -> Result<&mut Running, String> {
        if self.running.is_none() {
            self.running = Some(self.open()?);
        }
        self.running.as_mut().ok_or_else(|| reason("failed"))
    }

    fn call(&mut self, request: Request, payload: &[u8]) -> Result<(Answer, Vec<u8>), String> {
        let running = self.running()?;
        match running.call(&request, payload) {
            Some((Ok(answer), bytes)) => Ok((answer, bytes)),
            Some((Err(error), _)) => Err(error),
            None => {
                self.running = None;
                Err(reason("failed"))
            }
        }
    }

    pub fn embed_text(&mut self, texts: &[String], query: bool) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let request = Request::EmbedText {
            texts: texts.to_vec(),
            query,
        };
        match self.call(request, &[])? {
            (Answer::Vectors { count, width }, bytes) if count == texts.len() => {
                bytes_to_vectors(&bytes, count, width).ok_or_else(|| reason("failed"))
            }
            _ => Err(reason("failed")),
        }
    }

    pub fn embed_picture(&mut self, path: &Path) -> Result<Vec<f32>, String> {
        let picture = read_picture(path)?;
        match self.call(Request::EmbedPicture, &picture)? {
            (Answer::Vector { width }, bytes) if bytes.len() == width * 4 => {
                Ok(bytes_to_floats(&bytes))
            }
            _ => Err(reason("failed")),
        }
    }

    pub fn label(
        &mut self,
        path: &Path,
        labels: &[String],
        top: usize,
    ) -> Result<Vec<(String, f32)>, String> {
        if labels.is_empty() || top == 0 {
            return Ok(Vec::new());
        }
        let picture = read_picture(path)?;
        let request = Request::Label {
            labels: labels.to_vec(),
            top,
        };
        match self.call(request, &picture)? {
            (Answer::Labels { labels }, _) => Ok(labels),
            _ => Err(reason("failed")),
        }
    }

    pub fn speak(
        &mut self,
        text: &str,
        voice: &str,
        language: Option<&str>,
        speed: f32,
    ) -> Result<(Vec<f32>, u32), String> {
        let request = Request::Speak {
            text: text.to_string(),
            voice: voice.to_string(),
            language: language.map(str::to_string),
            speed,
        };
        match self.call(request, &[])? {
            (Answer::Speech { rate }, bytes) if bytes.len() % 4 == 0 => {
                Ok((bytes_to_floats(&bytes), rate))
            }
            _ => Err(reason("failed")),
        }
    }

    pub fn caption(&mut self, path: &Path) -> Result<String, String> {
        let picture = read_picture(path)?;
        match self.call(Request::Caption, &picture)? {
            (Answer::Caption { text }, _) => Ok(text),
            _ => Err(reason("failed")),
        }
    }
}
