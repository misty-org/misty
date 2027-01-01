//! A live picture of a page an agent works on, for the small view that floats over its chat.
//!
//! Chromium sends a picture when the page changes, and stops after a few until it hears that they were taken. So a
//! still page costs nothing, and a slow window gets fewer pictures instead of old ones. Every window that watches a page
//! shares one stream of it, which ends with the last of them or with the page.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use misty_cef::live::{subscribe_cdp_events, CdpEvent};
use serde_json::{json, Value};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, Webview};
use tokio::sync::{mpsc::UnboundedReceiver, Notify};

use super::page::AgentPage;
use super::picture_window;
use crate::agents::run_control::take_over;
use crate::browser::bot_pages::sign_in;
use crate::browser::{app_windows, is_agent_page, BrowserSessionState};

const FRAME: &str = "Page.screencastFrame";
const MOVED: &str = "Page.frameNavigated";
const MOVED_WITHIN: &str = "Page.navigatedWithinDocument";

const QUALITY: u32 = 65;
/// Sizes go up in steps, so a view that is being resized doesn't start the stream over at every pixel.
const STEP: f64 = 160.0;
const LARGEST: f64 = 1280.0;
/// At most about thirty pictures a second.
const PACE: Duration = Duration::from_millis(33);
/// How long an answer that the page asks for no sign-in counts. Going to another address ends it at once.
const TRUST: Duration = Duration::from_millis(500);
/// How long the page may take to say whether it asks for a sign-in.
const ASK: Duration = Duration::from_secs(3);
/// A window that takes this long to take a picture is gone.
const LOST: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_secs(3);
/// A page that was only just opened isn't there for Chromium yet.
const MOST_TRIES: u32 = 20;
const NOT_SHOWN: &str = "This page can't be shown here.";

/// What the view is told besides pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PictureNote {
    /// The page asks for a sign-in, or the person took it over, so it isn't pictured for now.
    Private,
    /// The page closed or fell asleep.
    Ended,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePictureRequest {
    /// Chromium's page.
    id: String,
    stream_id: String,
    /// How large it is shown, in the screen's own pixels.
    width: f64,
    height: f64,
    /// The run that works on the page now.
    #[serde(default)]
    run_id: Option<String>,
}

struct Viewer {
    stream: String,
    window: String,
    run: Option<String>,
    size: (f64, f64),
    frames: Channel<InvokeResponseBody>,
    notes: Channel<PictureNote>,
    /// The last picture it was sent, counted from one, and since when it hasn't said that it took it.
    has: u64,
    waits: Option<Instant>,
    told_private: bool,
}

#[derive(Default)]
struct Stream {
    viewers: Vec<Viewer>,
    wake: Arc<Notify>,
}

impl Stream {
    /// The size that is large enough for every viewer.
    fn size(&self) -> (u32, u32) {
        let most = |side: fn(&Viewer) -> f64| {
            let wanted = self.viewers.iter().map(side).fold(STEP, f64::max);
            ((wanted / STEP).ceil() * STEP).min(LARGEST) as u32
        };
        (most(|viewer| viewer.size.0), most(|viewer| viewer.size.1))
    }

    fn without_lost(&mut self, now: Instant) -> Vec<Viewer> {
        let lost = |viewer: &Viewer| {
            viewer
                .waits
                .is_some_and(|since| now.duration_since(since) > LOST)
        };
        let (gone, left) = std::mem::take(&mut self.viewers)
            .into_iter()
            .partition(lost);
        self.viewers = left;
        gone
    }

    /// Who takes picture `number` now: whoever took the one before and hasn't had this one.
    fn due(&mut self, number: u64, now: Instant) -> Vec<Channel<InvokeResponseBody>> {
        self.viewers
            .iter_mut()
            .filter(|viewer| viewer.waits.is_none() && viewer.has < number)
            .map(|viewer| {
                viewer.has = number;
                viewer.waits = Some(now);
                viewer.told_private = false;
                viewer.frames.clone()
            })
            .collect()
    }

    fn taken(&self, number: u64) -> bool {
        self.viewers
            .iter()
            .any(|viewer| viewer.waits.is_none() && viewer.has >= number)
    }

    fn not_told_private(&mut self) -> Vec<Channel<PictureNote>> {
        self.viewers
            .iter_mut()
            .filter(|viewer| !viewer.told_private)
            .map(|viewer| {
                viewer.told_private = true;
                viewer.notes.clone()
            })
            .collect()
    }
}

/// The streams that run, by Chromium's page. Nothing is sent to a window while this is held.
static STREAMS: LazyLock<Mutex<HashMap<String, Stream>>> = LazyLock::new(Mutex::default);

fn streams() -> MutexGuard<'static, HashMap<String, Stream>> {
    STREAMS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with<T>(page: &str, work: impl FnOnce(&mut Stream) -> T) -> Option<T> {
    streams().get_mut(page).map(work)
}

/// Takes viewers away and lets their streams notice.
fn leave(gone: impl Fn(&Viewer) -> bool) {
    let mut left = Vec::new();
    for stream in streams().values_mut() {
        let (leaving, staying): (Vec<_>, Vec<_>) = std::mem::take(&mut stream.viewers)
            .into_iter()
            .partition(&gone);
        stream.viewers = staying;
        if !leaving.is_empty() {
            stream.wake.notify_one();
            left.extend(leaving);
        }
    }
    drop(left);
}

/// A window closed, and everything it watched.
pub(crate) fn close_window(app: &AppHandle, window: &str) {
    leave(|viewer| viewer.window == window);
    picture_window::owner_closed(app, window);
}

/// Only a page that an agent works on, and only for the windows of the person whose page it is.
pub(super) fn may_see(app: &AppHandle, window: &str, id: &str) -> Result<(), String> {
    let owner = if window == picture_window::LABEL {
        picture_window::owner_of(id).ok_or(NOT_SHOWN)?
    } else {
        window.to_owned()
    };
    if !is_agent_page(id) || !app_windows::is_person_window(&owner) {
        return Err(NOT_SHOWN.to_owned());
    }
    let profile = app_windows::profile_for_owner(&owner);
    let state = app.state::<BrowserSessionState>();
    let sessions = state.sessions.lock().map_err(|_| NOT_SHOWN)?;
    sessions
        .get(id)
        .is_some_and(|page| page.window == owner || (profile.is_some() && page.profile == profile))
        .then_some(())
        .ok_or_else(|| NOT_SHOWN.to_owned())
}

#[tauri::command]
pub async fn browser_live_picture_start(
    caller: Webview,
    app: AppHandle,
    request: LivePictureRequest,
    frames: Channel<InvokeResponseBody>,
    notes: Channel<PictureNote>,
) -> Result<(), String> {
    may_see(&app, caller.label(), &request.id)?;
    let page = AgentPage::open(&app, &request.id)?;
    let viewer = Viewer {
        stream: request.stream_id,
        window: caller.label().to_owned(),
        run: request.run_id,
        size: shown_size(request.width, request.height),
        frames,
        notes,
        has: 0,
        waits: None,
        told_private: false,
    };
    let started = {
        let mut streams = streams();
        let first = !streams.contains_key(&request.id);
        let stream = streams.entry(request.id).or_default();
        stream.viewers.push(viewer);
        stream.wake.notify_one();
        first.then(|| stream.wake.clone())
    };
    if let Some(wake) = started {
        tauri::async_runtime::spawn(run(page, wake));
    }
    Ok(())
}

/// The view drew a picture and is ready for the next one, or is shown in another size.
#[tauri::command]
pub async fn browser_live_picture_seen(
    caller: Webview,
    stream_id: String,
    width: f64,
    height: f64,
) -> Result<(), String> {
    for stream in streams().values_mut() {
        let ours = stream
            .viewers
            .iter_mut()
            .find(|viewer| viewer.stream == stream_id && viewer.window == caller.label());
        if let Some(viewer) = ours {
            viewer.waits = None;
            viewer.size = shown_size(width, height);
            stream.wake.notify_one();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn browser_live_picture_stop(caller: Webview, stream_id: String) -> Result<(), String> {
    leave(|viewer| viewer.stream == stream_id && viewer.window == caller.label());
    Ok(())
}

fn shown_size(width: f64, height: f64) -> (f64, f64) {
    let side = |length: f64| {
        if length.is_finite() {
            length.clamp(1.0, LARGEST)
        } else {
            1.0
        }
    };
    (side(width), side(height))
}

async fn run(page: AgentPage, wake: Arc<Notify>) {
    let events = &mut subscribe_cdp_events(page.id(), &[FRAME, MOVED, MOVED_WITHIN]);
    loop {
        let open = watch(&page, events, &wake).await;
        if open {
            stop(&page).await;
            let _ = page
                .cdp(
                    "Emulation.setFocusEmulationEnabled",
                    json!({ "enabled": false }),
                )
                .await;
        }
        if over(page.id(), open) {
            return;
        }
    }
}

/// Ends the stream, unless someone began to watch again while it stopped.
fn over(id: &str, open: bool) -> bool {
    let ended = {
        let mut streams = streams();
        if open
            && streams
                .get(id)
                .is_some_and(|stream| !stream.viewers.is_empty())
        {
            return false;
        }
        streams.remove(id)
    };
    for viewer in ended.into_iter().flat_map(|stream| stream.viewers) {
        let _ = viewer.notes.send(PictureNote::Ended);
    }
    true
}

async fn stop(page: &AgentPage) {
    let _ = page.cdp("Page.stopScreencast", json!({})).await;
}

/// Most of an agent's pages lie out of sight, and Chromium draws nothing there. While a page is told that it has the
/// focus, Chromium counts it as captured and keeps drawing it where it is, as it does for a tab that is shared in a
/// call. Nothing comes to the front, and the keyboard stays where it was.
async fn start(page: &AgentPage, (width, height): (u32, u32)) -> Result<(), String> {
    stop(page).await;
    page.cdp(
        "Emulation.setFocusEmulationEnabled",
        json!({ "enabled": true }),
    )
    .await?;
    page.cdp(
        "Page.startScreencast",
        json!({
            "format": "jpeg",
            "quality": QUALITY,
            "maxWidth": width,
            "maxHeight": height,
            "everyNthFrame": 1,
        }),
    )
    .await?;
    Ok(())
}

struct Frame {
    number: u64,
    jpeg: Vec<u8>,
}

/// A picture, and what Chromium wants to hear back for it.
fn picture_in(params: &Value) -> Option<(i64, Vec<u8>)> {
    let jpeg = base64::engine::general_purpose::STANDARD
        .decode(params["data"].as_str()?)
        .ok()?;
    Some((params["sessionId"].as_i64()?, jpeg))
}

enum Answer {
    Shown,
    Private,
    /// The page is loading or busy. The view keeps the picture it has.
    Unsure,
}

async fn asked(page: &AgentPage, runs: &HashSet<String>) -> Answer {
    if runs.iter().any(|run| take_over::is_held(run)) {
        return Answer::Private;
    }
    let Ok(url) = page.url() else {
        return Answer::Unsure;
    };
    match tokio::time::timeout(ASK, sign_in::asks(page, &url)).await {
        Ok(Ok(true)) => Answer::Private,
        Ok(Ok(false)) => Answer::Shown,
        Ok(Err(_)) | Err(_) => Answer::Unsure,
    }
}

/// The size to ask for, and the runs that may be held. Nothing when nobody watches any more.
fn wanted(page: &AgentPage) -> Option<((u32, u32), HashSet<String>)> {
    let (gone, wanted) = with(page.id(), |stream| {
        let gone = stream.without_lost(Instant::now());
        let runs: HashSet<String> = stream
            .viewers
            .iter()
            .filter_map(|viewer| viewer.run.clone())
            .collect();
        let wanted = (!stream.viewers.is_empty()).then(|| (stream.size(), runs));
        (gone, wanted)
    })?;
    // One that is only slow asks again. For a window that is gone this does nothing.
    for viewer in gone {
        let _ = viewer.notes.send(PictureNote::Ended);
    }
    let (size, mut runs) = wanted?;
    let state = page.app().state::<BrowserSessionState>();
    let made_by = state
        .sessions
        .lock()
        .ok()
        .and_then(|sessions| sessions.get(page.id())?.agent_run_id.clone());
    runs.extend(made_by);
    Some((size, runs))
}

/// Sends pictures until nobody watches, which answers `true`, or the page is gone.
async fn watch(page: &AgentPage, events: &mut UnboundedReceiver<CdpEvent>, wake: &Notify) -> bool {
    let id = page.id();
    let mut running = None;
    let mut tries = 0;
    let mut number = 0;
    let mut last: Option<Frame> = None;
    let mut owed: Vec<i64> = Vec::new();
    let mut private = false;
    let mut asked_at: Option<Instant> = None;
    let mut paced = Instant::now();
    loop {
        let Some((size, runs)) = wanted(page) else {
            return true;
        };
        let trusted = asked_at.is_some_and(|at| at.elapsed() < TRUST);
        if !trusted || runs.iter().any(|run| take_over::is_held(run)) {
            match asked(page, &runs).await {
                Answer::Shown => {
                    private = false;
                    asked_at = Some(Instant::now());
                }
                Answer::Private => {
                    private = true;
                    asked_at = None;
                }
                Answer::Unsure => asked_at = None,
            }
        }
        if private {
            if running.take().is_some() {
                stop(page).await;
            }
            last = None;
            owed.clear();
            for notes in with(id, Stream::not_told_private).unwrap_or_default() {
                let _ = notes.send(PictureNote::Private);
            }
        } else if running != Some(size) {
            owed.clear();
            running = match start(page, size).await {
                Ok(()) => {
                    tries = 0;
                    Some(size)
                }
                Err(_) if tries == MOST_TRIES => return false,
                Err(_) => {
                    tries += 1;
                    None
                }
            };
        }

        if let (Some(frame), true) = (&last, asked_at.is_some()) {
            let due = with(id, |stream| stream.due(frame.number, Instant::now()));
            for frames in due.unwrap_or_default() {
                let _ = frames.send(InvokeResponseBody::Raw(frame.jpeg.clone()));
            }
            if !owed.is_empty() && with(id, |stream| stream.taken(frame.number)) == Some(true) {
                tokio::time::sleep(PACE.saturating_sub(paced.elapsed())).await;
                paced = Instant::now();
                for session in owed.drain(..) {
                    let _ = page
                        .cdp("Page.screencastFrameAck", json!({ "sessionId": session }))
                        .await;
                }
            }
        }

        let waits_for_page = running.is_none() || asked_at.is_none();
        tokio::select! {
            event = events.recv() => match event {
                None => return false,
                // A page inside this one moved, not the page itself.
                Some(event) if event.session.is_some() => {}
                Some(event) if event.method == FRAME => {
                    if let Some((session, jpeg)) = picture_in(&event.params) {
                        number += 1;
                        owed.push(session);
                        last = Some(Frame { number, jpeg });
                    }
                }
                Some(_) => asked_at = None,
            },
            () = wake.notified() => {}
            () = tokio::time::sleep(if waits_for_page { TRUST } else { TICK }) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewer(stream: &str, size: (f64, f64)) -> Viewer {
        Viewer {
            stream: stream.to_owned(),
            window: "window-1".to_owned(),
            run: None,
            size,
            frames: Channel::new(|_| Ok(())),
            notes: Channel::new(|_| Ok(())),
            has: 0,
            waits: None,
            told_private: false,
        }
    }

    #[test]
    fn a_slow_viewer_skips_pictures_and_still_gets_the_newest() {
        let mut stream = Stream {
            viewers: vec![viewer("fast", (1.0, 1.0)), viewer("slow", (1.0, 1.0))],
            ..Stream::default()
        };
        let now = Instant::now();
        assert_eq!(stream.due(1, now).len(), 2);
        assert!(!stream.taken(1));
        // Nobody is sent a second one before they took the first.
        assert!(stream.due(2, now).is_empty());
        stream.viewers[0].waits = None;
        assert!(stream.taken(1));
        assert_eq!(stream.due(2, now).len(), 1);
        stream.viewers[1].waits = None;
        assert_eq!(stream.due(3, now).len(), 1);
        assert_eq!(stream.viewers[1].has, 3);
    }

    #[test]
    fn a_viewer_that_stopped_answering_is_let_go() {
        let mut stream = Stream {
            viewers: vec![viewer("a", (1.0, 1.0)), viewer("b", (1.0, 1.0))],
            ..Stream::default()
        };
        let now = Instant::now();
        stream.viewers[0].waits = Some(now);
        assert!(stream.without_lost(now + LOST).is_empty());
        let gone = stream.without_lost(now + LOST + Duration::from_secs(1));
        assert_eq!(gone[0].stream, "a");
        assert_eq!(stream.viewers.len(), 1);
    }

    #[test]
    fn the_stream_is_large_enough_for_everyone_and_grows_in_steps() {
        let mut stream = Stream {
            viewers: vec![viewer("a", (630.0, 350.0)), viewer("b", (200.0, 500.0))],
            ..Stream::default()
        };
        assert_eq!(stream.size(), (640, 640));
        stream.viewers[0].size = shown_size(9_000.0, f64::NAN);
        assert_eq!(stream.size(), (1280, 640));
    }

    #[test]
    fn a_picture_comes_with_what_chromium_wants_back() {
        assert_eq!(
            picture_in(&json!({ "data": "/9j/", "sessionId": 7, "metadata": {} })),
            Some((7, vec![0xff, 0xd8, 0xff]))
        );
        assert_eq!(picture_in(&json!({ "data": "/9j/" })), None);
    }
}
