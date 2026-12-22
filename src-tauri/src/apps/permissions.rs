use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard};

use super::manifest::{ Permission};

struct Session {
    app_id: String,
    space_id: String,
    webview: String,
    allowed: HashSet<Permission>,
    paid: bool,
}

static SESSIONS: LazyLock<Mutex<HashMap<String, Session>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn sessions() -> MutexGuard<'static, HashMap<String, Session>> {
    SESSIONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

static CLOSINGS: LazyLock<Mutex<HashMap<String, u64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn closings() -> MutexGuard<'static, HashMap<String, u64>> {
    CLOSINGS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn close_window(webview: &str) {
    let mut sessions = sessions();
    *closings().entry(webview.to_owned()).or_insert(0) += 1;
    sessions.retain(|_, session| session.webview != webview);
}

#[cfg(test)]
mod tests {
    




}
