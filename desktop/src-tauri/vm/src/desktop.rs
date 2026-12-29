//! The desktop in a machine: what is on its screen, and the few things a Bot or its owner does there.
//!
//! Cua Driver runs inside the machine and does the work. It can do far more than this, but nothing else of it is passed
//! on: misty-agents can only ask for what [`Act`] names. Something that was sent and never confirmed is never sent
//! again, because nobody knows whether it happened.

use std::collections::HashMap;
use std::io::Cursor;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use microsandbox::sandbox::exec::ExecSink;
use microsandbox::{ExecControl, ExecEvent, Sandbox};
use serde_json::{Value, json};
use tokio::sync::{Mutex, mpsc};

use crate::wire::{Act, Answer, Control, OwnerInput, Place, Trouble};

const DRIVER_WAIT: Duration = Duration::from_secs(30);
/// The driver types 45 to 60 letters in a second.
const LETTER_WAIT: Duration = Duration::from_millis(40);
/// How long the driver may read a window, in milliseconds.
const READ_WAIT: u64 = 8_000;
const WINDOW_WAIT: Duration = Duration::from_secs(10);
const LONGEST_LINE: usize = 32 * 1024 * 1024;
const MOST_CONTROLS: usize = 300;
const MOST_WORDS: usize = 12_000;
/// What Misty can hand to an agent as one picture, in base64.
const LARGEST_PICTURE: usize = 1_200_000;
const BROWSERS: &[&str] = &["chromium", "chrome"];

#[derive(Default)]
pub struct Desktop {
    driver: Mutex<Option<Driver>>,
}

struct Driver {
    control: ExecControl,
    sink: ExecSink,
    said: mpsc::UnboundedReceiver<Value>,
    next: u64,
}

enum Missed {
    /// It may have been sent, and the driver says what it noticed.
    Perhaps(String),
    /// The driver understood and said no.
    Refused(String),
    /// It was sent, and nothing came back.
    Unsure,
    /// It couldn't be sent.
    Broken(String),
}

impl Driver {
    async fn open(sandbox: &Sandbox) -> Result<Self, Trouble> {
        let mut runs = sandbox
            .exec_stream_with("/usr/local/lib/misty/env", |run| {
                run.args(["cua-driver", "mcp", "--legacy-mcp"])
                    .user("bot")
                    .stdin_pipe()
            })
            .await
            .map_err(Trouble::failed)?;
        let control = runs.control();
        let sink = runs
            .take_stdin()
            .ok_or_else(|| Trouble::failed("The screen's helper takes no input."))?;
        let (say, said) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut line = Vec::new();
            while let Some(event) = runs.recv().await {
                let ExecEvent::Stdout(part) = event else {
                    continue;
                };
                for piece in part.split_inclusive(|byte| *byte == b'\n') {
                    line.extend_from_slice(piece);
                    if line.len() > LONGEST_LINE {
                        return;
                    }
                    if line.last() == Some(&b'\n') {
                        if let Ok(value) = serde_json::from_slice::<Value>(&line)
                            && say.send(value).is_err()
                        {
                            return;
                        }
                        line.clear();
                    }
                }
            }
        });
        let mut driver = Self {
            control,
            sink,
            said,
            next: 0,
        };
        let hello = json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "misty", "version": env!("CARGO_PKG_VERSION") },
        });
        driver
            .ask("initialize", hello, DRIVER_WAIT)
            .await
            .map_err(|missed| Trouble::failed(words_of(missed)))?;
        driver
            .send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await
            .map_err(Trouble::failed)?;
        driver
            .call("health_report", json!({}), DRIVER_WAIT)
            .await
            .map_err(|missed| Trouble::failed(words_of(missed)))?;
        Ok(driver)
    }

    async fn send(&self, message: &Value) -> Result<(), String> {
        let line = format!("{message}\n");
        match tokio::time::timeout(DRIVER_WAIT, self.sink.write(line)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Err("The screen's helper doesn't listen.".to_owned()),
        }
    }

    /// Without this it would go on with what nobody waits for any more, such as a long text.
    async fn end(self) {
        let _ = tokio::time::timeout(Duration::from_secs(5), self.control.kill()).await;
    }

    async fn ask(&mut self, method: &str, params: Value, wait: Duration) -> Result<Value, Missed> {
        self.next += 1;
        let id = self.next;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.send(&message).await.map_err(Missed::Broken)?;
        let until = tokio::time::Instant::now() + wait;
        loop {
            let Ok(Some(said)) = tokio::time::timeout_at(until, self.said.recv()).await else {
                return Err(Missed::Unsure);
            };
            if said["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(why) = said["error"]["message"].as_str() {
                return Err(refused(why));
            }
            return Ok(said["result"].clone());
        }
    }

    async fn call(
        &mut self,
        tool: &str,
        arguments: Value,
        wait: Duration,
    ) -> Result<Value, Missed> {
        let said = self
            .ask(
                "tools/call",
                json!({ "name": tool, "arguments": arguments }),
                wait,
            )
            .await?;
        if said["isError"].as_bool() == Some(true) {
            return Err(missed(&said));
        }
        Ok(said)
    }
}

/// What the driver says about something that didn't work. Unless it is clear that nothing was sent, it may have been.
fn missed(said: &Value) -> Missed {
    let about = &said["structuredContent"];
    let why = words(said);
    let nothing_sent = matches!(about["effect"].as_str(), Some("refused" | "none"))
        || about["effect"].is_null()
            && (about["status"] == "refused"
                || about["code"] == "foreground_unavailable"
                || ["Unknown key", "Failed to launch"]
                    .iter()
                    .any(|start| why.starts_with(start)));
    if nothing_sent {
        refused(&why)
    } else {
        Missed::Perhaps(why.chars().take(600).collect())
    }
}

/// Whether it was done and the window in front then changed, as when a key opens a dialog or a click closes one. The
/// driver wants to go back to the window from before, can't, and calls that a failure.
fn moved_on(why: &str) -> bool {
    why.contains("restoring focus failed")
}

fn refused(why: &str) -> Missed {
    Missed::Refused(why.chars().take(600).collect())
}

/// What a Bot hears about an action. The driver notices when nothing on the screen seems to have changed.
fn done(said: &Value, mut answer: Value) -> Value {
    if said["structuredContent"]["effect"] == "suspected_noop" {
        answer["note"] = json!("Nothing seems to have changed. Look before you try it again.");
    }
    if said["moved_on"] == true {
        answer["note"] = json!("Another window came to the front. Look before you go on.");
    }
    answer
}

fn words_of(missed: Missed) -> String {
    match missed {
        Missed::Refused(why) | Missed::Perhaps(why) | Missed::Broken(why) => why,
        Missed::Unsure => "The screen's helper didn't answer.".to_owned(),
    }
}

/// The text an MCP answer holds.
fn words(said: &Value) -> String {
    said["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The picture an MCP answer holds, as a JPEG that is small enough to hand on.
fn picture(said: &Value) -> Option<Value> {
    let part = said["content"]
        .as_array()?
        .iter()
        .find(|part| part["type"] == "image")?;
    let bytes = STANDARD.decode(part["data"].as_str()?).ok()?;
    let seen = image::load_from_memory(&bytes).ok()?.into_rgb8();
    for quality in [80, 60, 40] {
        let mut out = Cursor::new(Vec::new());
        let coder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        if seen.write_with_encoder(coder).is_err() {
            return None;
        }
        let data = STANDARD.encode(out.into_inner());
        if data.len() <= LARGEST_PICTURE {
            return Some(json!({
                "data": data,
                "type": "image/jpeg",
                "width": seen.width(),
                "height": seen.height(),
            }));
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
struct Window {
    id: u64,
    pid: i64,
    title: String,
    front: i64,
    program: String,
}

impl Window {
    fn place(&self) -> Place {
        Place {
            window: self.id,
            pid: self.pid,
        }
    }

    fn said(&self) -> Value {
        json!({
            "window": self.id,
            "pid": self.pid,
            "title": self.title,
            "program": self.program,
            "browser": is_browser(&self.program),
        })
    }
}

fn is_browser(program: &str) -> bool {
    BROWSERS.iter().any(|name| program.starts_with(name))
}

fn windows_of(said: &Value) -> Vec<Window> {
    said["structuredContent"]["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|window| {
            Some(Window {
                id: window["window_id"].as_u64()?,
                pid: window["pid"].as_i64()?,
                title: window["title"].as_str().unwrap_or_default().to_owned(),
                front: window["z_index"].as_i64().unwrap_or(-1),
                program: String::new(),
            })
        })
        .collect()
}

/// One control as the driver lists it now, with the handle to use it.
struct Found {
    control: Control,
    handle: String,
    value: Option<String>,
    works: bool,
    focused: bool,
}

fn controls_of(said: &Value, place: Place) -> Vec<Found> {
    let mut same: HashMap<(String, String), usize> = HashMap::new();
    said["structuredContent"]["elements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|element| {
            let text = |names: &[&str]| {
                names
                    .iter()
                    .find_map(|name| element[*name].as_str())
                    .map(|said| said.trim().to_owned())
            };
            let role = text(&["role"]).unwrap_or_default();
            let mut name = text(&["label", "name", "title"]).unwrap_or_default();
            // A field without a name is called by what is typed in it, which says nothing about the field.
            if element["value"]
                .as_str()
                .is_some_and(|value| value.trim() == name)
            {
                name.clear();
            }
            let count = same.entry((role.clone(), name.clone())).or_default();
            let nth = *count;
            *count += 1;
            Some(Found {
                handle: text(&["element_token", "token"])?,
                value: element["value"]
                    .as_str()
                    .map(|value| value.chars().take(2000).collect()),
                works: element["enabled"].as_bool() != Some(false)
                    && element["disabled"].as_bool() != Some(true),
                focused: element["focused"].as_bool() == Some(true),
                control: Control {
                    window: place.window,
                    pid: place.pid,
                    role,
                    name,
                    nth,
                },
            })
        })
        .collect()
}

/// What a field holds after something was typed. Many apps no longer say a field's name once it has text, so then the same
/// kind of control in the same row is taken for it.
fn what_it_holds(all: Vec<Found>, control: &Control, handle: &str) -> Option<String> {
    let row = |handle: &str| handle.rsplit(':').next().map(str::to_owned);
    let at = all
        .iter()
        .position(|found| found.control == *control)
        .or_else(|| {
            all.iter().position(|found| {
                found.control.role == control.role
                    && found.control.name.is_empty()
                    && row(&found.handle) == row(handle)
            })
        })?;
    all.into_iter().nth(at)?.value
}

/// The menu or list that is open over a window.
fn popup_of(said: &Value, pid: i64) -> Option<Place> {
    let popup = said["structuredContent"]["popups"].as_array()?.last()?;
    Some(Place {
        window: popup["window_id"].as_u64()?,
        pid: popup["pid"].as_i64().unwrap_or(pid),
    })
}

/// The text of a window that nothing can be done with, such as a paragraph.
fn text_of(said: &Value) -> String {
    let mut all = String::new();
    for row in said["structuredContent"]["observations"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(line) = row["label"].as_str().or(row["value"].as_str()) else {
            continue;
        };
        if all.len() + line.len() > MOST_WORDS {
            all.push_str("\n[more text left out]");
            break;
        }
        all.push_str(line.trim());
        all.push('\n');
    }
    all.trim().to_owned()
}

impl Desktop {
    /// Asks for something that changes nothing, so it can be asked again after the driver was started anew.
    async fn read(&self, sandbox: &Sandbox, tool: &str, arguments: Value) -> Answer {
        let mut kept = self.driver.lock().await;
        for again in [true, false] {
            let driver = match &mut *kept {
                Some(driver) => driver,
                none => none.insert(Driver::open(sandbox).await?),
            };
            match driver.call(tool, arguments.clone(), DRIVER_WAIT).await {
                Ok(said) => return Ok(said),
                Err(Missed::Refused(why) | Missed::Perhaps(why)) => {
                    return Err(Trouble::new("refused", why));
                }
                Err(missed) => {
                    if let Some(driver) = kept.take() {
                        driver.end().await;
                    }
                    if !again {
                        return Err(Trouble::failed(words_of(missed)));
                    }
                }
            }
        }
        Err(Trouble::gone())
    }

    /// Does something on the screen, once.
    async fn does(&self, sandbox: &Sandbox, tool: &str, arguments: Value, what: &str) -> Answer {
        self.does_within(sandbox, tool, arguments, what, DRIVER_WAIT)
            .await
    }

    async fn does_within(
        &self,
        sandbox: &Sandbox,
        tool: &str,
        arguments: Value,
        what: &str,
        wait: Duration,
    ) -> Answer {
        let mut kept = self.driver.lock().await;
        let driver = match &mut *kept {
            Some(driver) => driver,
            none => none.insert(Driver::open(sandbox).await?),
        };
        let trouble = match driver.call(tool, arguments, wait).await {
            Ok(said) => return Ok(said),
            Err(Missed::Refused(why)) => return Err(Trouble::new("refused", why)),
            Err(Missed::Perhaps(why)) if moved_on(&why) => return Ok(json!({ "moved_on": true })),
            Err(Missed::Perhaps(_)) => return Err(Trouble::unsure(what)),
            Err(Missed::Broken(why)) => Trouble::failed(why),
            Err(Missed::Unsure) => Trouble::unsure(what),
        };
        if let Some(driver) = kept.take() {
            driver.end().await;
        }
        Err(trouble)
    }

    async fn windows(&self, sandbox: &Sandbox) -> Result<Vec<Window>, Trouble> {
        let said = self
            .read(sandbox, "list_windows", json!({ "on_screen_only": true }))
            .await?;
        let mut windows = windows_of(&said);
        windows.sort_by_key(|window| std::cmp::Reverse(window.front));
        if windows.is_empty() {
            return Ok(windows);
        }
        // A window's title is whatever its page says. The program behind it is asked of the system.
        let asks = windows
            .iter()
            .map(|window| {
                format!(
                    "printf '%s ' {0}; cat /proc/{0}/comm 2>/dev/null || echo",
                    window.pid
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        let said = sandbox
            .exec("/bin/sh", ["-c".to_owned(), asks])
            .await
            .map_err(Trouble::failed)?;
        let programs = programs_of(&String::from_utf8_lossy(said.stdout_bytes()));
        for window in &mut windows {
            window.program = programs.get(&window.pid).cloned().unwrap_or_default();
        }
        Ok(windows)
    }

    /// What is in a window. A look and an action have to see equally far.
    async fn window(
        &self,
        sandbox: &Sandbox,
        place: Place,
        picture: bool,
    ) -> Result<Value, Trouble> {
        self.read(
            sandbox,
            "get_window_state",
            json!({
                "pid": place.pid,
                "window_id": place.window,
                "include_screenshot": picture,
                "tree_format": "elements",
                "max_elements": MOST_CONTROLS,
                "timeout_ms": READ_WAIT,
            }),
        )
        .await
    }

    /// The control as it is now. Between a look and a click, a page can change what is under a handle.
    async fn found(&self, sandbox: &Sandbox, control: &Control) -> Result<Found, Trouble> {
        let place = Place {
            window: control.window,
            pid: control.pid,
        };
        let said = self.window(sandbox, place, false).await?;
        let found = controls_of(&said, place)
            .into_iter()
            .find(|found| found.control == *control)
            .ok_or_else(|| {
                Trouble::new(
                    "changed",
                    format!(
                        "{} isn't on the screen any more. Look again.",
                        called(control)
                    ),
                )
            })?;
        if !found.works {
            return Err(Trouble::new(
                "refused",
                format!("{} can't be used right now.", called(control)),
            ));
        }
        Ok(found)
    }

    pub async fn act(&self, sandbox: &Sandbox, act: Act) -> Answer {
        match act {
            Act::Windows => {
                let windows = self.windows(sandbox).await?;
                Ok(json!({ "windows": windows.iter().map(Window::said).collect::<Vec<_>>() }))
            }
            Act::Look { place, picture } => {
                let seen = self.look(sandbox, place, picture).await;
                // The window in front can close while this looks, as after Save. Then another one is in front.
                if place.is_none() && seen.as_ref().is_err_and(|why| why.code == "refused") {
                    return self.look(sandbox, None, picture).await;
                }
                seen
            }
            Act::Click { control, double } => {
                let found = self.found(sandbox, &control).await?;
                let count = if double { 2 } else { 1 };
                let said = self
                    .does(
                        sandbox,
                        "click",
                        json!({
                            "pid": control.pid,
                            "element_token": found.handle,
                            "count": count,
                            "delivery_mode": "foreground",
                        }),
                        "The click",
                    )
                    .await?;
                Ok(done(&said, json!({ "clicked": called(&control) })))
            }
            Act::Type { control, text } => {
                let found = self.found(sandbox, &control).await?;
                let wait = DRIVER_WAIT
                    + LETTER_WAIT * u32::try_from(text.chars().count()).unwrap_or(u32::MAX / 100);
                self.does_within(
                    sandbox,
                    "type_text",
                    json!({
                        "pid": control.pid,
                        "window_id": control.window,
                        "element_token": found.handle,
                        "text": text,
                        "delivery_mode": "foreground",
                    }),
                    "The text",
                    wait,
                )
                .await?;
                // Keys can get lost on the way, so what the field holds now is what counts.
                let place = Place {
                    window: control.window,
                    pid: control.pid,
                };
                let reads = match self.window(sandbox, place, false).await {
                    Ok(said) => what_it_holds(controls_of(&said, place), &control, &found.handle),
                    Err(_) => None,
                };
                Ok(json!({ "typed_into": called(&control), "reads": reads }))
            }
            Act::Key {
                place,
                key,
                modifiers,
            } => {
                let said = self
                    .does(
                        sandbox,
                        "press_key",
                        json!({
                            "pid": place.pid,
                            "window_id": place.window,
                            "key": key,
                            "modifiers": modifiers,
                            "delivery_mode": "foreground",
                        }),
                        "The key",
                    )
                    .await?;
                Ok(done(&said, json!({ "pressed": key })))
            }
            Act::Scroll {
                place,
                direction,
                amount,
            } => {
                self.does(
                    sandbox,
                    "scroll",
                    json!({
                        "pid": place.pid,
                        "window_id": place.window,
                        "direction": direction,
                        "amount": amount.clamp(1, 50),
                        "delivery_mode": "foreground",
                    }),
                    "The scrolling",
                )
                .await?;
                Ok(json!({ "scrolled": direction }))
            }
            Act::Drag { place, from, to } => {
                self.does(
                    sandbox,
                    "drag",
                    json!({
                        "pid": place.pid,
                        "window_id": place.window,
                        "from_x": from[0],
                        "from_y": from[1],
                        "to_x": to[0],
                        "to_y": to[1],
                        "delivery_mode": "foreground",
                    }),
                    "The drag",
                )
                .await?;
                Ok(json!({ "dragged": true }))
            }
            Act::Open { app, address } => self.open(sandbox, &app, address).await,
        }
    }

    async fn look(&self, sandbox: &Sandbox, place: Option<Place>, wanted: bool) -> Answer {
        let windows = self.windows(sandbox).await?;
        let window = match place {
            Some(place) => Some(
                windows
                    .iter()
                    .find(|window| window.id == place.window && window.pid == place.pid)
                    .ok_or_else(|| Trouble::new("changed", "This window is closed. Look again."))?,
            ),
            None => windows.first(),
        };
        let mut said = json!({ "windows": windows.iter().map(Window::said).collect::<Vec<_>>() });
        let Some(window) = window else {
            if wanted {
                let screen = self.read(sandbox, "get_desktop_state", json!({})).await?;
                said["picture"] = json!(picture(&screen));
            }
            return Ok(said);
        };
        let state = self.window(sandbox, window.place(), wanted).await?;
        let mut controls = controls_of(&state, window.place());
        let mut text = text_of(&state);
        // An open menu or list is a window of its own, which no list of windows has. It is in front, so it comes first.
        if let Some(popup) = popup_of(&state, window.pid) {
            // It can close while this looks.
            if let Ok(open) = self.window(sandbox, popup, false).await {
                let mut first = controls_of(&open, popup);
                first.append(&mut controls);
                controls = first;
                text = format!("{}\n{text}", text_of(&open)).trim().to_owned();
            }
        }
        said["window"] = window.said();
        said["text"] = json!(text);
        said["more"] = json!(state["structuredContent"]["elements_complete"] == false);
        said["controls"] = controls
            .iter()
            .map(|found| {
                json!({
                    "control": found.control,
                    "value": found.value,
                    "works": found.works,
                    "focused": found.focused,
                })
            })
            .collect();
        if wanted {
            said["picture"] = json!(picture(&state));
        }
        Ok(said)
    }

    async fn open(&self, sandbox: &Sandbox, app: &str, address: Option<String>) -> Answer {
        const WHAT: &str = "Opening the app";
        let before = self.windows(sandbox).await?;
        let is_open = |window: &&Window| {
            if address.is_some() {
                is_browser(&window.program)
            } else {
                window.program.eq_ignore_ascii_case(app)
            }
        };
        // Most apps have one window and answer a second start with nothing new, so the driver would call it a failure.
        if let Some(window) = before.iter().find(is_open) {
            if let Some(address) = &address {
                self.show_address(sandbox, address).await?;
            }
            let place = json!({ "pid": window.pid, "window_id": window.id });
            self.does(sandbox, "bring_to_front", place, WHAT).await?;
            return Ok(json!({ "window": window.said(), "was_open": true }));
        }
        let arguments = match &address {
            Some(address) => json!({ "name": "chromium", "additional_arguments": [address] }),
            None => json!({ "name": app }),
        };
        self.does(sandbox, "launch_app", arguments, WHAT).await?;
        let before: Vec<u64> = before.iter().map(|window| window.id).collect();
        let until = Instant::now() + WINDOW_WAIT;
        loop {
            // It was opened, whatever goes wrong from here.
            let windows = self
                .windows(sandbox)
                .await
                .map_err(|_| Trouble::unsure(WHAT))?;
            if let Some(window) = windows.iter().find(|window| !before.contains(&window.id)) {
                return Ok(json!({ "window": window.said() }));
            }
            if Instant::now() > until {
                return Ok(json!({ "window": null }));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// Hands an address to the browser that is open, which shows it in a tab of its own.
    async fn show_address(&self, sandbox: &Sandbox, address: &str) -> Result<(), Trouble> {
        let words = ["timeout", "10", "chromium", address].map(str::to_owned);
        let said = sandbox
            .exec_with("/usr/local/lib/misty/env", |run| {
                run.args(words).user("bot").timeout(DRIVER_WAIT)
            })
            .await
            .map_err(Trouble::failed)?;
        if said.status().success {
            return Ok(());
        }
        Err(Trouble::failed(
            "The browser didn't take the address.".to_owned(),
        ))
    }

    pub async fn frame(&self, sandbox: &Sandbox) -> Answer {
        let screen = self.read(sandbox, "get_desktop_state", json!({})).await?;
        let picture =
            picture(&screen).ok_or_else(|| Trouble::failed("The screen gave no picture."))?;
        Ok(json!({ "picture": picture }))
    }

    /// The owner's own hand. It goes past the driver, which is the Bot's.
    pub async fn owner(&self, sandbox: &Sandbox, input: OwnerInput) -> Answer {
        let (args, typed) = keys_for(input)?;
        let mut all = vec!["xdotool".to_owned()];
        all.extend(args);
        let done = sandbox
            .exec_with("/usr/local/lib/misty/env", |run| {
                let run = run.args(all).user("bot").timeout(DRIVER_WAIT);
                match typed {
                    Some(text) => run.stdin_bytes(text.into_bytes()),
                    None => run,
                }
            })
            .await
            .map_err(Trouble::failed)?;
        if !done.status().success {
            return Err(Trouble::failed(
                String::from_utf8_lossy(done.stderr_bytes())
                    .trim()
                    .to_owned(),
            ));
        }
        Ok(json!({}))
    }
}

fn called(control: &Control) -> String {
    let role = if control.role.is_empty() {
        "control"
    } else {
        &control.role
    };
    format!("{role} “{}”", control.name)
}

fn programs_of(said: &str) -> HashMap<i64, String> {
    said.lines()
        .filter_map(|line| {
            let (pid, program) = line.split_once(' ')?;
            Some((pid.parse().ok()?, program.trim().to_owned()))
        })
        .collect()
}

/// The words for `xdotool`, and what it reads. Typed text goes in through its input, never as a word of a command.
fn keys_for(input: OwnerInput) -> Result<(Vec<String>, Option<String>), Trouble> {
    let to = |x: u32, y: u32| {
        ["mousemove", "--sync"]
            .map(str::to_owned)
            .into_iter()
            .chain([x.to_string(), y.to_string()])
    };
    let words = |said: &[&str]| {
        said.iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>()
    };
    Ok(match input {
        OwnerInput::Click {
            x,
            y,
            double,
            right,
        } => {
            let mut args: Vec<String> = to(x, y).collect();
            args.push("click".to_owned());
            if double {
                args.extend(words(&["--repeat", "2", "--delay", "80"]));
            }
            args.push(if right { "3" } else { "1" }.to_owned());
            (args, None)
        }
        OwnerInput::Drag { from, to: end } => {
            let mut args: Vec<String> = to(from[0], from[1]).collect();
            args.extend(words(&["mousedown", "1"]));
            args.extend(to(end[0], end[1]));
            args.extend(words(&["mouseup", "1"]));
            (args, None)
        }
        OwnerInput::Scroll { x, y, steps } => {
            let mut args: Vec<String> = to(x, y).collect();
            let count = steps.unsigned_abs().clamp(1, 20).to_string();
            args.extend(words(&["click", "--repeat", &count, "--delay", "10"]));
            args.push(if steps < 0 { "4" } else { "5" }.to_owned());
            (args, None)
        }
        OwnerInput::Text { text } => {
            if text.len() > 20_000 {
                return Err(Trouble::new("refused", "This is too much text at once."));
            }
            (
                words(&["type", "--clearmodifiers", "--delay", "4", "--file", "-"]),
                Some(text),
            )
        }
        OwnerInput::Key { key } => {
            let fine = !key.is_empty()
                && key.len() <= 40
                && key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'+');
            if !fine {
                return Err(Trouble::new("refused", "This isn't a key."));
            }
            (
                vec!["key".to_owned(), "--clearmodifiers".to_owned(), key],
                None,
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Place = Place { window: 9, pid: 4 };

    #[test]
    fn controls_with_the_same_name_are_told_apart() {
        let said = json!({ "structuredContent": { "elements": [
            { "role": "push button", "label": "OK", "element_token": "s1:1" },
            { "role": "text", "name": "Title", "element_token": "s1:2", "value": "Hi" },
            { "role": "push button", "label": "OK", "element_token": "s1:3", "enabled": false },
            { "role": "label", "label": "no handle" },
        ] } });
        let found = controls_of(&said, PLACE);
        assert_eq!(found.len(), 3);
        assert_eq!((found[0].control.nth, found[2].control.nth), (0, 1));
        assert_eq!(found[2].handle, "s1:3");
        assert!(!found[2].works);
        assert_eq!(found[1].value.as_deref(), Some("Hi"));
        assert_eq!(found[1].control.name, "Title");
    }

    #[test]
    fn what_is_in_a_field_is_not_its_name() {
        let field = |said: Value| {
            let said = json!({ "structuredContent": { "elements": [said] } });
            controls_of(&said, PLACE).remove(0)
        };
        let empty = json!({ "role": "text", "element_token": "s1:1", "unlabelled": true });
        let filled =
            json!({ "role": "text", "element_token": "s2:1", "label": "Hi", "value": "Hi " });
        let filled = field(filled);
        assert_eq!(filled.control, field(empty).control);
        assert_eq!(filled.value.as_deref(), Some("Hi "));
        // The name of the field is gone with the text in it, and it is still the field in that row.
        let named = json!({ "role": "text", "element_token": "s1:1", "label": "Name:" });
        let named = field(named);
        let held = |handle: &str| {
            what_it_holds(
                vec![field(json!({
                    "role": "text", "element_token": handle, "label": "Hi", "value": "Hi",
                }))],
                &named.control,
                &named.handle,
            )
        };
        assert_eq!(held("s2:1").as_deref(), Some("Hi"));
        assert_eq!(held("s2:4"), None);
    }

    #[test]
    fn what_may_have_been_sent_is_never_a_plain_refusal() {
        let said =
            |effect: &str| json!({ "isError": true, "structuredContent": { "effect": effect } });
        for effect in ["unknown", "partial", "unverifiable", "something new"] {
            assert!(
                matches!(missed(&said(effect)), Missed::Perhaps(_)),
                "{effect}"
            );
        }
        // As the driver words it when there is no effect to read.
        let failed = |code: &str, why: &str| {
            missed(&json!({
                "isError": true,
                "content": [{ "type": "text", "text": why }],
                "structuredContent": { "code": code },
            }))
        };
        let dialog = "input may have been sent, but restoring focus failed: not_restored";
        let left = "input interrupted: focus moved away from the guarded window";
        for (why, done) in [(dialog, true), (left, false), ("something new", false)] {
            let missed = failed("tool_invocation_failed", why);
            assert!(
                matches!(missed, Missed::Perhaps(said) if moved_on(&said) == done),
                "{why}"
            );
        }
        for (code, why) in [
            ("tool_invocation_failed", "Unknown key: nokey"),
            ("foreground_unavailable", "no input was sent"),
        ] {
            assert!(matches!(failed(code, why), Missed::Refused(_)), "{why}");
        }
        for effect in ["refused", "none"] {
            assert!(
                matches!(missed(&said(effect)), Missed::Refused(_)),
                "{effect}"
            );
        }
    }

    #[test]
    fn an_open_menu_is_found_by_its_own_window() {
        let said = json!({ "structuredContent": { "popups": [{ "window_id": 12 }] } });
        let popup = popup_of(&said, 4).expect("a menu");
        assert_eq!((popup.window, popup.pid), (12, 4));
        let none = json!({ "structuredContent": { "popups": [] } });
        assert!(popup_of(&none, 4).is_none());
    }

    #[test]
    fn the_program_behind_a_window_decides_whether_it_is_a_browser() {
        let programs = programs_of("12 chromium\n13 mousepad\n14 \n");
        assert!(is_browser(&programs[&12]));
        assert!(!is_browser(&programs[&13]));
        assert!(!is_browser(&programs[&14]));
    }

    #[test]
    fn what_the_owner_types_is_never_a_word_of_the_command() {
        let (args, typed) = keys_for(OwnerInput::Text {
            text: "--help; rm".to_owned(),
        })
        .unwrap_or_else(|trouble| panic!("{}", trouble.message));
        assert!(
            !args
                .iter()
                .any(|word| word.contains("; rm") || word == "--help")
        );
        assert_eq!(typed.as_deref(), Some("--help; rm"));
        for wrong in ["", "a b", "--file", "Return; ls"] {
            let key = wrong.to_owned();
            assert!(keys_for(OwnerInput::Key { key }).is_err(), "{wrong}");
        }
        assert!(
            keys_for(OwnerInput::Key {
                key: "ctrl+Return".to_owned()
            })
            .is_ok()
        );
    }

    #[test]
    fn a_picture_becomes_a_small_jpeg() {
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(20, 10, image::Rgba([10, 20, 30, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("a picture");
        let said = json!({ "content": [
            { "type": "text", "text": "a window" },
            { "type": "image", "data": STANDARD.encode(png.into_inner()), "mimeType": "image/png" },
        ] });
        let made = picture(&said).expect("a picture");
        assert_eq!(
            (made["width"].as_u64(), made["height"].as_u64()),
            (Some(20), Some(10))
        );
        assert_eq!(made["type"], "image/jpeg");
    }
}
