use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use misty_core::protocol::{NotificationSeverity, RunState, Sound};
use misty_core::text::clip;

use crate::host::runs::journal::Meta;
use crate::host::settings::Settings;

const SAME_NOTICE: Duration = Duration::from_secs(60);
const TITLE_CHARS: usize = 120;
const BODY_CHARS: usize = 200;
#[cfg(target_os = "macos")]
const APP_BUNDLE: &str = "com.mistysys.desktop";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub title: String,
    pub body: String,
    pub route: Option<String>,
    pub sound: Option<Sound>,
    pub severity: NotificationSeverity,
}

pub(crate) type Deliver = Arc<dyn Fn(Notice, bool) + Send + Sync>;

pub(crate) struct Notices {
    settings: Arc<Settings>,
    deliver: Deliver,
    sent: Mutex<HashMap<String, Instant>>,
}

pub(crate) fn notice_for(before: RunState, meta: &Meta) -> Option<(String, Notice)> {
    let who = meta
        .agent
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("Your agent");
    let body = meta.title.clone().unwrap_or_default();
    let live = |state| {
        matches!(
            state,
            RunState::Running | RunState::Waiting | RunState::Resumed
        )
    };
    let (kind, title, sound, severity) = match (before, meta.state) {
        (from, RunState::Waiting) if from != RunState::Waiting => (
            "waiting",
            format!("{who} is waiting for you"),
            Sound::Request,
            NotificationSeverity::NeedsAction,
        ),
        (from, RunState::Exited) if live(from) => {
            let failed = meta
                .processes
                .iter()
                .rev()
                .find_map(|process| process.exit)
                .is_some_and(|exit| {
                    exit.code.is_some_and(|code| code != 0) || exit.signal.is_some()
                });
            if failed {
                (
                    "failed",
                    format!("{who} stopped"),
                    Sound::Request,
                    NotificationSeverity::Failure,
                )
            } else {
                (
                    "finished",
                    format!("{who} finished"),
                    Sound::Done,
                    NotificationSeverity::Done,
                )
            }
        }
        _ => return None,
    };
    Some((
        format!("{}:{kind}", meta.run_id),
        Notice {
            title: clip(&title, TITLE_CHARS),
            body: clip(&body, BODY_CHARS),
            route: None,
            sound: Some(sound),
            severity,
        },
    ))
}

impl Notices {
    pub(crate) fn new(settings: Arc<Settings>, deliver: Deliver) -> Self {
        Self {
            settings,
            deliver,
            sent: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn native(settings: Arc<Settings>) -> Self {
        Self::new(settings, Arc::new(show_natively))
    }

    fn first(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.retain(|_, at| now.saturating_duration_since(*at) < SAME_NOTICE);
        if sent.contains_key(key) {
            return false;
        }
        sent.insert(key.to_owned(), now);
        true
    }

    pub(crate) fn run_changed(&self, before: RunState, meta: &Meta, app_attached: bool) {
        let Some((key, notice)) = notice_for(before, meta) else {
            return;
        };
        let kept = self.settings.kept();
        if app_attached || !kept.severity_enabled(notice.severity) || !self.first(&key) {
            return;
        }
        let enabled = notice.sound.is_some_and(|sound| kept.sound_enabled(sound));
        (self.deliver)(notice, enabled);
    }

    pub(crate) fn turn_ended(&self, meta: &Meta, failed: bool, app_attached: bool) {
        let kept = self.settings.kept();
        let severity = if failed {
            NotificationSeverity::Failure
        } else {
            NotificationSeverity::Done
        };
        let key = format!(
            "{}:turn:{}",
            meta.run_id,
            if failed { "failed" } else { "finished" }
        );
        if app_attached || !kept.severity_enabled(severity) || !self.first(&key) {
            return;
        }
        let who = meta
            .agent
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("Your agent");
        let (title, sound) = if failed {
            (format!("{who} stopped"), Sound::Request)
        } else {
            (format!("{who} finished"), Sound::Done)
        };
        (self.deliver)(
            Notice {
                title: clip(&title, TITLE_CHARS),
                body: clip(meta.title.as_deref().unwrap_or_default(), BODY_CHARS),
                route: None,
                sound: Some(sound),
                severity,
            },
            kept.sound_enabled(sound),
        );
    }

    pub(crate) fn asked_by_app(&self, title: &str, body: &str, route: &str, sound: Option<Sound>) {
        let severity = match sound {
            Some(Sound::Request) => NotificationSeverity::NeedsAction,
            Some(Sound::Done) => NotificationSeverity::Done,
            None => NotificationSeverity::Info,
        };
        self.asked_by_app_with_severity(title, body, route, sound, severity);
    }

    pub(crate) fn asked_by_app_with_severity(
        &self,
        title: &str,
        body: &str,
        route: &str,
        sound: Option<Sound>,
        severity: NotificationSeverity,
    ) {
        let kept = self.settings.kept();
        if !kept.severity_enabled(severity) {
            return;
        }
        let route = (route.starts_with('/') && !route.starts_with("//") && !route.contains("://"))
            .then(|| route.to_owned());
        (self.deliver)(
            Notice {
                title: clip(title, TITLE_CHARS),
                body: clip(body, BODY_CHARS),
                route,
                sound,
                severity,
            },
            sound.is_some_and(|sound| kept.sound_enabled(sound)),
        );
    }

    pub(crate) fn asked_by_agent(
        &self,
        agent: Option<&str>,
        title: &str,
        body: &str,
        app_attached: bool,
    ) -> bool {
        let kept = self.settings.kept();
        if app_attached || !kept.severity_enabled(NotificationSeverity::NeedsAction) {
            return false;
        }
        let who = agent
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("An agent");
        (self.deliver)(
            Notice {
                title: clip(&format!("{who}: {}", title.trim()), TITLE_CHARS),
                body: clip(body, BODY_CHARS),
                route: None,
                sound: None,
                severity: NotificationSeverity::NeedsAction,
            },
            false,
        );
        true
    }

    pub(crate) fn terminal_agent_transition(
        &self,
        terminal_id: &str,
        agent: Option<&str>,
        title: Option<&str>,
        before: misty_core::protocol::AgentState,
        after: misty_core::protocol::AgentState,
        app_attached: bool,
    ) {
        if before != misty_core::protocol::AgentState::Working {
            return;
        }
        let (kind, verb, sound, severity) = match after {
            misty_core::protocol::AgentState::Blocked => (
                "blocked",
                "is waiting for input",
                Sound::Request,
                NotificationSeverity::NeedsAction,
            ),
            misty_core::protocol::AgentState::Idle => {
                ("done", "finished", Sound::Done, NotificationSeverity::Done)
            }
            _ => return,
        };
        let kept = self.settings.kept();
        if !kept.severity_enabled(severity) {
            return;
        }
        let key = format!("terminal:{terminal_id}:{kind}");
        if !self.first(&key) {
            return;
        }
        let enabled = kept.sound_enabled(sound);
        if app_attached {
            crate::host::terminal::sound::play(sound.into(), enabled);
            return;
        }
        let who = agent
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("Terminal agent");
        (self.deliver)(
            Notice {
                title: clip(&format!("{who} {verb}"), TITLE_CHARS),
                body: clip(title.unwrap_or_default(), BODY_CHARS),
                route: None,
                sound: Some(sound),
                severity,
            },
            enabled,
        );
    }
}

fn show_natively(notice: Notice, sounds: bool) {
    if let Some(sound) = notice.sound {
        crate::host::terminal::sound::play(sound.into(), sounds);
    }
    if std::env::var_os("MISTY_HOST_DISABLE_NOTICES").is_some() {
        return;
    }
    let _ = crate::host::terminal::thread_spawn::spawn_named("misty-host-notice", move || {
        show(&notice);
    });
}

#[cfg(target_os = "macos")]
fn show(notice: &Notice) {
    let _ = mac_notification_sys::set_application(APP_BUNDLE);
    let response = mac_notification_sys::Notification::new()
        .title(&notice.title)
        .message(&notice.body)
        .wait_for_click(notice.route.is_some())
        .send();
    if let (Ok(mac_notification_sys::NotificationResponse::Click), Some(route)) =
        (response, notice.route.as_deref())
    {
        let _ = std::process::Command::new("/usr/bin/open")
            .args(["-b", APP_BUNDLE, &format!("misty://open{route}")])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

#[cfg(windows)]
fn show(notice: &Notice) {
    let body = (!notice.body.is_empty()).then_some(notice.body.as_str());
    let _ = crate::host::terminal::platform::show_desktop_notification(&notice.title, body);
}

#[cfg(target_os = "linux")]
fn show(notice: &Notice) {
    let mut shown = notify_rust::Notification::new();
    shown
        .appname("Misty")
        .summary(&notice.title)
        .body(&notice.body);
    if notice.route.is_some() {
        shown.action("default", "Open");
    }
    let (Ok(handle), Some(route)) = (shown.show(), notice.route.as_deref()) else {
        return;
    };
    handle.wait_for_action(|action| {
        if action == "default" {
            let _ = std::process::Command::new("xdg-open")
                .arg(format!("misty://open{route}"))
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    });
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn show(_notice: &Notice) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::runs::journal::ProcRecord;
    use misty_core::protocol::ProcessExit;

    fn meta(state: RunState, code: Option<i32>) -> Meta {
        Meta {
            run_id: "r1".into(),
            account: "a".into(),
            engine: Some("claude".into()),
            agent: Some("Scout".into()),
            title: Some("Pricing audit".into()),
            session_id: None,
            request: None,
            state,
            waiting: state == RunState::Waiting,
            resumed: false,
            started_at_ms: 0,
            exited_at_ms: None,
            forgotten_at_ms: None,
            invocations: Vec::new(),
            mcp_tokens: Vec::new(),
            request_id: None,
            needs_review: false,
            conversation: None,
            folder: None,
            processes: vec![ProcRecord {
                key: "k".into(),
                index: 0,
                pid: 1,
                pgid: None,
                start_token: None,
                program: "claude".into(),
                exit: code.map(|code| ProcessExit {
                    code: Some(code),
                    signal: None,
                }),
                lost: false,
                streams: Default::default(),
            }],
        }
    }

    type Seen = Arc<Mutex<Vec<(Notice, bool)>>>;

    fn collect() -> (Arc<Settings>, Notices, Seen) {
        let root = tempfile::tempdir().unwrap();
        let settings = Arc::new(Settings::load(root.path().join("settings.json")));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let into = seen.clone();
        let notices = Notices::new(
            settings.clone(),
            Arc::new(move |notice, sounds| into.lock().unwrap().push((notice, sounds))),
        );
        (settings, notices, seen)
    }

    #[test]
    fn a_notice_names_the_agent_and_never_what_was_said() {
        let (_, notice) = notice_for(RunState::Running, &meta(RunState::Waiting, None)).unwrap();
        assert_eq!(notice.title, "Scout is waiting for you");
        assert_eq!(notice.body, "Pricing audit");
        assert_eq!(notice.sound, Some(Sound::Request));
        let (_, notice) = notice_for(RunState::Running, &meta(RunState::Exited, Some(0))).unwrap();
        assert_eq!(notice.title, "Scout finished");
        assert_eq!(notice.sound, Some(Sound::Done));
        let (_, notice) = notice_for(RunState::Waiting, &meta(RunState::Exited, Some(1))).unwrap();
        assert_eq!(notice.title, "Scout stopped");
        let mut carried = meta(RunState::Exited, None);
        carried.processes[0].exit = Some(ProcessExit {
            code: None,
            signal: None,
        });
        let (_, notice) = notice_for(RunState::Running, &carried).unwrap();
        assert_eq!(notice.title, "Scout finished");
        assert_eq!(notice.sound, Some(Sound::Done));
        carried.processes[0].exit = Some(ProcessExit {
            code: None,
            signal: Some(9),
        });
        let (_, notice) = notice_for(RunState::Running, &carried).unwrap();
        assert_eq!(notice.title, "Scout stopped");
        assert!(notice_for(RunState::Exited, &meta(RunState::Exited, Some(0))).is_none());
        assert!(notice_for(RunState::Running, &meta(RunState::Interrupted, None)).is_none());
        assert!(notice_for(RunState::Waiting, &meta(RunState::Running, None)).is_none());
    }

    #[test]
    fn one_notice_per_change_and_none_while_misty_is_open_or_notices_are_off() {
        let (settings, notices, seen) = collect();
        let waiting = meta(RunState::Waiting, None);
        notices.run_changed(RunState::Running, &waiting, false);
        notices.run_changed(RunState::Running, &waiting, false);
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert!(seen.lock().unwrap()[0].1);
        let finished = meta(RunState::Exited, Some(0));
        notices.run_changed(RunState::Running, &finished, true);
        assert_eq!(seen.lock().unwrap().len(), 1);
        settings
            .apply(misty_core::protocol::HostSettingsPatch {
                sounds: Some(false),
                ..Default::default()
            })
            .unwrap();
        notices.run_changed(RunState::Running, &finished, false);
        assert_eq!(seen.lock().unwrap().len(), 2);
        assert!(!seen.lock().unwrap()[1].1);
        settings
            .apply(misty_core::protocol::HostSettingsPatch {
                notices: Some(false),
                ..Default::default()
            })
            .unwrap();
        let other = Meta {
            run_id: "r2".into(),
            ..meta(RunState::Waiting, None)
        };
        notices.run_changed(RunState::Running, &other, false);
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn disabling_one_agent_sound_preserves_both_notices_and_the_other_sound() {
        let (settings, notices, seen) = collect();
        settings
            .apply(misty_core::protocol::HostSettingsPatch {
                agent_finished: Some(false),
                ..Default::default()
            })
            .unwrap();
        notices.run_changed(RunState::Running, &meta(RunState::Waiting, None), false);
        notices.run_changed(RunState::Running, &meta(RunState::Exited, Some(0)), false);
        settings
            .apply(misty_core::protocol::HostSettingsPatch {
                agent_finished: Some(true),
                agent_needs_input: Some(false),
                ..Default::default()
            })
            .unwrap();
        notices.asked_by_app("Waiting", "", "/", Some(Sound::Request));
        notices.asked_by_app("Finished", "", "/", Some(Sound::Done));
        let enabled: Vec<_> = seen.lock().unwrap().iter().map(|entry| entry.1).collect();
        assert_eq!(enabled, [true, false, false, true]);
    }

    #[test]
    fn an_agents_notice_names_it_and_waits_for_misty_to_be_closed_and_notices_on() {
        let (settings, notices, seen) = collect();
        assert!(!notices.asked_by_agent(Some("Scout"), "Done", "", true));
        assert!(notices.asked_by_agent(Some("Scout"), "Misty: sign in", "", false));
        assert_eq!(seen.lock().unwrap()[0].0.title, "Scout: Misty: sign in");
        assert!(notices.asked_by_agent(None, "Hi", "", false));
        assert_eq!(seen.lock().unwrap()[1].0.title, "An agent: Hi");
        settings
            .apply(misty_core::protocol::HostSettingsPatch {
                notices: Some(false),
                ..Default::default()
            })
            .unwrap();
        assert!(!notices.asked_by_agent(Some("Scout"), "Done", "", false));
        notices.asked_by_app("Ana mentioned you", "", "/spaces/s1/chat", None);
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn per_severity_switches_gate_os_notifications() {
        let (settings, notices, seen) = collect();
        // Info is off by default; done/failure/needs_action are on.
        notices.asked_by_app("Background update", "", "/", None);
        assert_eq!(seen.lock().unwrap().len(), 0);
        settings
            .apply(misty_core::protocol::HostSettingsPatch {
                notify_done: Some(false),
                notify_info: Some(true),
                ..Default::default()
            })
            .unwrap();
        notices.run_changed(RunState::Running, &meta(RunState::Exited, Some(0)), false);
        assert_eq!(seen.lock().unwrap().len(), 0);
        notices.asked_by_app("Background update", "", "/", None);
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert_eq!(
            seen.lock().unwrap()[0].0.severity,
            NotificationSeverity::Info
        );
        notices.run_changed(RunState::Running, &meta(RunState::Exited, Some(1)), false);
        assert_eq!(seen.lock().unwrap().len(), 2);
        assert_eq!(
            seen.lock().unwrap()[1].0.severity,
            NotificationSeverity::Failure
        );
    }
}
