// T3 Code useThreadLifecycle.tsx at 3230a8a3 (MIT © 2026 T3 Tools Inc.).
// Only identifiers travel between windows. No deep links, draft or folder data.
use super::*;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadRoute {
    account: String,
    profile: String,
    space_id: String,
    project_id: String,
    channel_id: String,
    thread_id: String,
    agent_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadWindowRequest {
    route: ThreadRoute,
    window_id: String,
    ticket: String,
    returning: bool,
}

#[derive(Clone)]
struct Pair {
    scope: String,
    source_label: String,
    source: WindowState,
    route: ThreadRoute,
    ticket: String,
    pending: bool,
}

static PAIRS: Mutex<BTreeMap<String, Pair>> = Mutex::new(BTreeMap::new());
const CHANGED: &str = "The account, Space or original thread window changed.";

pub(super) fn reset() {
    if let Ok(mut entries) = PAIRS.lock() {
        entries.clear();
    }
}

pub(super) fn forget(window_id: &str) {
    if let Ok(mut entries) = PAIRS.lock() {
        entries.retain(|id, entry| id != window_id && entry.source.window_id != window_id);
    }
}

fn verify(label: &str, scope: &str, route: &ThreadRoute) -> Result<WindowState, String> {
    let window = window_state(label).ok_or(CHANGED)?;
    if !is_person_window(label)
        || window.profile != route.profile
        || window.space.as_ref() != Some(&route.space_id)
        || ![
            &route.profile,
            &route.account,
            &route.space_id,
            &route.channel_id,
            &route.thread_id,
            &route.agent_id,
        ]
        .iter()
        .all(|key| valid_key(key))
        || (!route.project_id.is_empty() && !valid_key(&route.project_id))
        || route.space_id == "none"
        || route.space_id == "personal"
        || current_scope() != scope
    {
        return Err(CHANGED.into());
    }
    let (origin, account) = scope.split_once('|').ok_or(CHANGED)?;
    if account != route.account {
        return Err(CHANGED.into());
    }
    let url = crate::account::session::server(origin)?;
    crate::account::session::current(&url)?.require_account(&url, account)?;
    Ok(window)
}

pub(super) fn take(label: &str) -> Option<ThreadRoute> {
    let id = window_state(label)?.window_id;
    let pair = PAIRS.lock().ok()?.get(&id)?.clone();
    if !pair.pending
        || verify(label, &pair.scope, &pair.route).ok()?.window_id != id
        || verify(&pair.source_label, &pair.scope, &pair.route).ok()? != pair.source
    {
        return None;
    }
    let mut entries = PAIRS.lock().ok()?;
    let live = entries.get_mut(&id)?;
    if !live.pending || live.ticket != pair.ticket {
        return None;
    }
    live.pending = false;
    Some(pair.route)
}

pub(super) fn request<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    req: ThreadWindowRequest,
) -> Result<(), String> {
    let scope = current_scope();
    let source = verify(label, &scope, &req.route)?;
    if req.window_id != source.window_id || !valid_key(&req.ticket) {
        return Err(CHANGED.into());
    }
    if req.returning {
        let pair = PAIRS
            .lock()
            .map_err(|_| CHANGED)?
            .get(&req.window_id)
            .cloned()
            .ok_or(CHANGED)?;
        if pair.pending
            || pair.scope != scope
            || pair.route != req.route
            || verify(&pair.source_label, &scope, &req.route)? != pair.source
        {
            return Err(CHANGED.into());
        }
        let original = app.get_window(&pair.source_label).ok_or(CHANGED)?;
        // The source knows the random ticket and independently checks its live
        // session and thread. Never send a user-supplied path or close a tab.
        app.emit_to(
            pair.source_label.as_str(),
            "misty://thread-return",
            pair.ticket,
        )
        .map_err(|_| CHANGED)?;
        lifecycle::focus(&original);
        return Ok(());
    }
    let window = OpenWindow {
        profile: source.profile.clone(),
        space: source.space.clone(),
        window_id: uuid::Uuid::new_v4().to_string(),
        geometry: None,
    };
    let id = window.window_id.clone();
    PAIRS.lock().map_err(|_| CHANGED)?.insert(
        id.clone(),
        Pair {
            scope,
            source_label: label.to_owned(),
            source,
            route: req.route,
            ticket: req.ticket,
            pending: true,
        },
    );
    // A new ID may not reclaim an unrelated closed window's saved tabs.
    lifecycle::open_window(app, window).inspect_err(|_| forget(&id))
}
