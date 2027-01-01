//! Buddy proactive suggestions (yellow notepad plan cards under the notch),
//! multi-account connector slots (e.g. `gmail:work`, `gmail:personal`), and cron-style routines.
//!
//! Privacy & safety contract:
//! - Opt-in per source (`connected_apps`, `tasks_workspaces`, `web_search`).
//! - Local-only plan storage inside app data dir (never sent to `misty-server`).
//! - Every plan card requires explicit **`Confirm`** before dispatching any acting agent run.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Timelike};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

pub const PROACTIVE_EVENT: &str = "misty://buddy-proactive";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProactiveSources {
    pub connected_apps: bool,
    pub tasks_workspaces: bool,
    pub web_search: bool,
}

impl Default for ProactiveSources {
    fn default() -> Self {
        Self {
            connected_apps: false,
            tasks_workspaces: true,
            web_search: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorAccountSlot {
    pub id: String,
    /// Provider slug (e.g. `"gmail"`, `"calendar"`, `"linear"`, `"notion"`).
    pub provider: String,
    /// Human label (e.g. `"Work"`, `"Personal"`).
    pub label: String,
    /// Whether Buddy may read this account slot during proactive scans / routines.
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProactivePlanCard {
    pub id: String,
    pub title: String,
    pub source: String,
    pub account_label: Option<String>,
    /// Short reason shown on the hanging chip under the notch.
    pub summary: String,
    /// Step-by-step plan rendered on the yellow notepad when hovered.
    pub plan_steps: Vec<String>,
    /// Exact prompt dispatched only when the user clicks **`Confirm`**.
    pub prompt: String,
    pub created_at_ms: u64,
    pub status: String, // "pending" | "confirmed" | "dismissed"
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BuddyRoutine {
    pub id: String,
    pub name: String,
    /// Simple human schedule: `"daily"`, `"weekdays"`, `"mon"`, `"tue"`, `"wed"`, `"thu"`, `"fri"`, `"sat"`, `"sun"`.
    pub day_rule: String,
    /// Local hour (0..=23) and minute (0..=59).
    pub hour: u8,
    pub minute: u8,
    pub prompt: String,
    pub account_slot_id: Option<String>,
    pub enabled: bool,
    pub last_fired_day: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProactiveStore {
    pub morning_scan_enabled: bool,
    pub morning_hour: u8,
    pub sources: ProactiveSources,
    pub account_slots: Vec<ConnectorAccountSlot>,
    pub cards: Vec<ProactivePlanCard>,
    pub routines: Vec<BuddyRoutine>,
    pub last_scan_day: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProactiveSnapshot {
    pub morning_scan_enabled: bool,
    pub morning_hour: u8,
    pub sources: ProactiveSources,
    pub account_slots: Vec<ConnectorAccountSlot>,
    pub cards: Vec<ProactivePlanCard>,
    pub routines: Vec<BuddyRoutine>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static STORE: LazyLock<Mutex<ProactiveStore>> = LazyLock::new(|| {
    Mutex::new(ProactiveStore {
        morning_scan_enabled: false,
        morning_hour: 9,
        sources: ProactiveSources::default(),
        account_slots: Vec::new(),
        cards: Vec::new(),
        routines: Vec::new(),
        last_scan_day: None,
    })
});

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn store_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("buddy").join("proactive.json"))
}

fn load_from_disk(app: &AppHandle) {
    let Some(path) = store_path(app) else {
        return;
    };
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<ProactiveStore>(&raw) {
            *STORE.lock().unwrap_or_else(|p| p.into_inner()) = parsed;
        }
    }
}

fn save_to_disk() {
    let Some(app) = APP.get() else {
        return;
    };
    let Some(path) = store_path(app) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let snap = STORE.lock().unwrap_or_else(|p| p.into_inner()).clone();
    if let Ok(raw) = serde_json::to_string_pretty(&snap) {
        let _ = std::fs::write(path, raw);
    }
}

pub(crate) fn snapshot() -> ProactiveSnapshot {
    let s = STORE.lock().unwrap_or_else(|p| p.into_inner());
    ProactiveSnapshot {
        morning_scan_enabled: s.morning_scan_enabled,
        morning_hour: s.morning_hour,
        sources: s.sources.clone(),
        account_slots: s.account_slots.clone(),
        cards: s
            .cards
            .iter()
            .filter(|c| c.status == "pending")
            .cloned()
            .collect(),
        routines: s.routines.clone(),
    }
}

fn emit() {
    if let Some(app) = APP.get() {
        let _ = app.emit(PROACTIVE_EVENT, snapshot());
    }
}

fn today_key() -> String {
    let now = chrono::Local::now();
    format!("{:04}-{:02}-{:02}", now.year(), now.month(), now.day())
}

pub(crate) fn routine_due_now(
    r: &BuddyRoutine,
    weekday: chrono::Weekday,
    hour: u8,
    minute: u8,
    today: &str,
) -> bool {
    if !r.enabled || r.last_fired_day.as_deref() == Some(today) {
        return false;
    }
    if r.hour != hour || minute < r.minute || minute > r.minute.saturating_add(2) {
        return false;
    }
    let rule = r.day_rule.trim().to_ascii_lowercase();
    match rule.as_str() {
        "daily" => true,
        "weekdays" => !matches!(weekday, chrono::Weekday::Sat | chrono::Weekday::Sun),
        "mon" | "monday" => weekday == chrono::Weekday::Mon,
        "tue" | "tuesday" => weekday == chrono::Weekday::Tue,
        "wed" | "wednesday" => weekday == chrono::Weekday::Wed,
        "thu" | "thursday" => weekday == chrono::Weekday::Thu,
        "fri" | "friday" => weekday == chrono::Weekday::Fri,
        "sat" | "saturday" => weekday == chrono::Weekday::Sat,
        "sun" | "sunday" => weekday == chrono::Weekday::Sun,
        _ => false,
    }
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    load_from_disk(app);

    // Lightweight 60s scheduler for morning scan & voice routines.
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            let now = chrono::Local::now();
            let day = today_key();
            let hour = now.hour() as u8;
            let minute = now.minute() as u8;
            let weekday = now.weekday();

            let (run_morning, due_routines) = {
                let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
                let morning = s.morning_scan_enabled
                    && hour >= s.morning_hour
                    && s.last_scan_day.as_deref() != Some(day.as_str());
                if morning {
                    s.last_scan_day = Some(day.clone());
                }
                let mut due = Vec::new();
                for r in &mut s.routines {
                    if routine_due_now(r, weekday, hour, minute, &day) {
                        r.last_fired_day = Some(day.clone());
                        due.push(r.clone());
                    }
                }
                (morning, due)
            };

            if run_morning {
                run_local_scan();
            }
            if !due_routines.is_empty() {
                for r in due_routines {
                    add_card(ProactivePlanCard {
                        id: format!("rtn-{}", uuid::Uuid::new_v4().simple()),
                        title: r.name.clone(),
                        source: "routine".into(),
                        account_label: r.account_slot_id.clone(),
                        summary: format!(
                            "Scheduled routine ({} {:02}:{:02})",
                            r.day_rule, r.hour, r.minute
                        ),
                        plan_steps: vec![
                            "Review routine prompt below".into(),
                            "Click Confirm to run in Buddy".into(),
                        ],
                        prompt: r.prompt,
                        created_at_ms: now_epoch_ms(),
                        status: "pending".into(),
                    });
                }
                save_to_disk();
                emit();
            }
        }
    });
}

fn add_card(card: ProactivePlanCard) {
    let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
    s.cards.insert(0, card);
    s.cards.truncate(12);
}

/// Build fresh opt-in local plan cards from enabled sources (strictly pending until user clicks `Confirm`).
pub(crate) fn run_local_scan() -> ProactiveSnapshot {
    let (sources, slots) = {
        let s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        (s.sources.clone(), s.account_slots.clone())
    };
    let ts = now_epoch_ms();
    let mut generated = Vec::new();

    if sources.connected_apps {
        for slot in slots.iter().filter(|s| s.enabled) {
            generated.push(ProactivePlanCard {
                id: format!("pro-{}", uuid::Uuid::new_v4().simple()),
                title: format!("Triage {} ({})", slot.provider, slot.label),
                source: "connected_apps".into(),
                account_label: Some(slot.label.clone()),
                summary: format!("Scan new items in {} · {}", slot.provider, slot.label),
                plan_steps: vec![
                    format!("Read recent unread items from {} ({})", slot.provider, slot.label),
                    "Group urgent items and draft concise replies".into(),
                    "Ask before sending or modifying anything".into(),
                ],
                prompt: format!(
                    "Check my {} ({}) account for anything urgent and summarize suggested replies without sending.",
                    slot.provider, slot.label
                ),
                created_at_ms: ts,
                status: "pending".into(),
            });
        }
    }

    if sources.tasks_workspaces {
        generated.push(ProactivePlanCard {
            id: format!("pro-{}", uuid::Uuid::new_v4().simple()),
            title: "Morning workspace digest".into(),
            source: "tasks_workspaces".into(),
            account_label: None,
            summary: "Check frontmost app & open priorities".into(),
            plan_steps: vec![
                "Read current screen context (no raw screenshot stored)".into(),
                "Suggest top 3 next steps for today".into(),
            ],
            prompt: "Summarize what is on my screen and suggest my top 3 focused next steps."
                .into(),
            created_at_ms: ts,
            status: "pending".into(),
        });
    }

    if sources.web_search {
        generated.push(ProactivePlanCard {
            id: format!("pro-{}", uuid::Uuid::new_v4().simple()),
            title: "Quick web brief".into(),
            source: "web_search".into(),
            account_label: None,
            summary: "Opted-in web updates ready to fetch".into(),
            plan_steps: vec![
                "Search headlines for your active topics".into(),
                "Show a compact summary card on screen".into(),
            ],
            prompt: "Give me a brief update on topics related to my active workspace.".into(),
            created_at_ms: ts,
            status: "pending".into(),
        });
    }

    {
        let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        s.cards
            .retain(|c| c.status == "pending" && c.source == "routine");
        for card in generated {
            s.cards.push(card);
        }
        s.cards.truncate(12);
        s.last_scan_day = Some(today_key());
    }
    save_to_disk();
    emit();
    snapshot()
}

pub(crate) fn update_settings(
    morning_scan_enabled: Option<bool>,
    morning_hour: Option<u8>,
    sources: Option<ProactiveSources>,
) -> ProactiveSnapshot {
    {
        let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(en) = morning_scan_enabled {
            s.morning_scan_enabled = en;
        }
        if let Some(hr) = morning_hour {
            s.morning_hour = hr.min(23);
        }
        if let Some(src) = sources {
            s.sources = src;
        }
    }
    save_to_disk();
    emit();
    snapshot()
}

pub(crate) fn upsert_account_slot(slot: ConnectorAccountSlot) -> Result<ProactiveSnapshot, String> {
    if slot.provider.trim().is_empty() || slot.label.trim().is_empty() {
        return Err("Provider and account label are required.".into());
    }
    {
        let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(existing) = s.account_slots.iter_mut().find(|a| a.id == slot.id) {
            *existing = slot;
        } else {
            let mut next = slot;
            if next.id.trim().is_empty() {
                next.id = format!(
                    "{}:{}",
                    next.provider.to_ascii_lowercase(),
                    uuid::Uuid::new_v4().simple()
                );
            }
            s.account_slots.push(next);
        }
    }
    save_to_disk();
    emit();
    Ok(snapshot())
}

pub(crate) fn remove_account_slot(id: &str) -> ProactiveSnapshot {
    {
        let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        s.account_slots.retain(|a| a.id != id);
    }
    save_to_disk();
    emit();
    snapshot()
}

pub(crate) fn upsert_routine(mut routine: BuddyRoutine) -> Result<ProactiveSnapshot, String> {
    if routine.name.trim().is_empty() || routine.prompt.trim().is_empty() {
        return Err("Routine name and prompt are required.".into());
    }
    routine.hour = routine.hour.min(23);
    routine.minute = routine.minute.min(59);
    {
        let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        if routine.id.trim().is_empty() {
            routine.id = format!("rt-{}", uuid::Uuid::new_v4().simple());
        }
        if let Some(existing) = s.routines.iter_mut().find(|r| r.id == routine.id) {
            *existing = routine;
        } else {
            s.routines.push(routine);
        }
    }
    save_to_disk();
    emit();
    Ok(snapshot())
}

pub(crate) fn remove_routine(id: &str) -> ProactiveSnapshot {
    {
        let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        s.routines.retain(|r| r.id != id);
    }
    save_to_disk();
    emit();
    snapshot()
}

/// Take a pending plan card when the user clicks **`Confirm`** and return its prompt to dispatch.
pub(crate) fn confirm_card(id: &str) -> Result<String, String> {
    let prompt = {
        let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        let card = s
            .cards
            .iter_mut()
            .find(|c| c.id == id && c.status == "pending")
            .ok_or("Plan card not found or already handled.")?;
        card.status = "confirmed".into();
        card.prompt.clone()
    };
    save_to_disk();
    emit();
    Ok(prompt)
}

pub(crate) fn dismiss_card(id: &str) -> ProactiveSnapshot {
    {
        let mut s = STORE.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(card) = s.cards.iter_mut().find(|c| c.id == id) {
            card.status = "dismissed".into();
        }
    }
    save_to_disk();
    emit();
    snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routine_matches_expected_weekday_and_window() {
        let r = BuddyRoutine {
            id: "1".into(),
            name: "Inbox check".into(),
            day_rule: "tue".into(),
            hour: 17,
            minute: 0,
            prompt: "Check inbox".into(),
            account_slot_id: None,
            enabled: true,
            last_fired_day: None,
        };
        assert!(routine_due_now(
            &r,
            chrono::Weekday::Tue,
            17,
            0,
            "2026-12-22"
        ));
        assert!(!routine_due_now(
            &r,
            chrono::Weekday::Wed,
            17,
            0,
            "2026-12-23"
        ));
        assert!(!routine_due_now(
            &r,
            chrono::Weekday::Tue,
            16,
            59,
            "2026-12-22"
        ));

        let mut fired = r;
        fired.last_fired_day = Some("2026-12-22".into());
        assert!(!routine_due_now(
            &fired,
            chrono::Weekday::Tue,
            17,
            0,
            "2026-12-22"
        ));
    }
}
