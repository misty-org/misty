use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{Emitter, Manager};

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Manual {
    Stop,
    UntilQuit,
    Minutes15,
    Hour,
    Hours2,
}

#[derive(Clone, Copy, Default, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AwakeStatus {
    active: bool,
    manual: bool,
    until: Option<i64>,
}

// Each window owns only its agent request. An explicit user hold lasts across
// window changes and expires in the native process even if the webview sleeps.
#[derive(Clone, Default)]
struct Requests {
    agents: BTreeSet<String>,
    manual: bool,
    until: Option<i64>,
}

impl Requests {
    fn status(&self) -> AwakeStatus {
        AwakeStatus {
            active: self.manual || !self.agents.is_empty(),
            manual: self.manual,
            until: self.until,
        }
    }

    fn update(&mut self, label: &str, hold: Option<bool>, manual: Option<Manual>) {
        match hold {
            Some(true) => {
                self.agents.insert(label.to_owned());
            }
            Some(false) => {
                self.agents.remove(label);
            }
            None => {}
        }
        if let Some(request) = manual {
            self.manual = !matches!(request, Manual::Stop);
            let minutes = match request {
                Manual::Minutes15 => Some(15),
                Manual::Hour => Some(60),
                Manual::Hours2 => Some(120),
                _ => None,
            };
            self.until = minutes.map(|m| chrono::Utc::now().timestamp_millis() + m * 60_000);
        }
    }

    fn expire(&mut self, deadline: i64) {
        if self.until == Some(deadline) {
            self.manual = false;
            self.until = None;
        }
    }
}

static REQUESTS: Mutex<Requests> = Mutex::new(Requests {
    agents: BTreeSet::new(),
    manual: false,
    until: None,
});

fn change(
    app: &tauri::AppHandle,
    update: impl FnOnce(&mut Requests),
) -> Result<AwakeStatus, String> {
    let mut requests = REQUESTS.lock().map_err(|_| "keep_awake_unavailable")?;
    let previous = requests.status();
    let mut next = requests.clone();
    update(&mut next);
    let status = next.status();
    if previous.active != status.active {
        platform::set(status.active)?;
    }
    *requests = next;
    if previous != status {
        let _ = app.emit("misty://keep-awake", status);
    }
    Ok(status)
}

#[tauri::command]
pub fn power_keep_awake(
    window: tauri::Window,
    hold: Option<bool>,
    manual: Option<Manual>,
) -> Result<AwakeStatus, String> {
    let app = window.app_handle();
    let status = change(app, |requests| {
        requests.update(window.label(), hold, manual)
    })?;
    if let (Some(_), Some(until)) = (manual, status.until) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let left = (until - chrono::Utc::now().timestamp_millis()).max(0);
            tokio::time::sleep(Duration::from_millis(left as u64)).await;
            let _ = change(&app, |requests| requests.expire(until));
        });
    }
    Ok(status)
}

pub fn window_closed(app: &tauri::AppHandle, label: &str) {
    let _ = change(app, |requests| requests.update(label, Some(false), None));
}

#[cfg(test)]
mod request_tests {
    use super::{Manual, Requests};

    #[test]
    fn closing_one_window_or_expiring_a_timer_does_not_release_another_agent() {
        let mut requests = Requests::default();
        requests.update("one", Some(true), Some(Manual::Hour));
        let until = requests.until.unwrap();
        requests.update("two", Some(true), None);
        requests.update("one", Some(false), None);
        requests.expire(until);
        assert!(requests.status().active);
        assert!(!requests.status().manual);
        requests.update("two", Some(false), None);
        assert!(!requests.status().active);
    }

    #[test]
    fn expired_timer_cannot_cancel_a_later_user_hold() {
        let mut requests = Requests::default();
        requests.update("one", None, Some(Manual::Minutes15));
        let old = requests.until.unwrap();
        requests.update("one", None, Some(Manual::UntilQuit));
        requests.expire(old);
        assert!(requests.status().manual);
        requests.update("two", None, Some(Manual::Stop));
        assert!(!requests.status().active);
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;

    static HOLD: Mutex<Option<Child>> = Mutex::new(None);

    pub fn set(hold: bool) -> Result<(), String> {
        let mut guard = HOLD.lock().map_err(|_| "keep_awake_unavailable")?;
        if hold {
            let alive = guard
                .as_mut()
                .is_some_and(|child| matches!(child.try_wait(), Ok(None)));
            if !alive {
                let child = Command::new("/usr/bin/caffeinate")
                    .args(["-i", "-w", &std::process::id().to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|error| format!("keep_awake_unavailable: {error}"))?;
                *guard = Some(child);
            }
        } else if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        Ok(())
    }
}

#[cfg(windows)]
mod platform {
    use std::sync::mpsc::{channel, Sender};
    use std::sync::Mutex;
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };

    static HOLD: Mutex<Option<Sender<()>>> = Mutex::new(None);

    pub fn set(hold: bool) -> Result<(), String> {
        let mut guard = HOLD.lock().map_err(|_| "keep_awake_unavailable")?;
        if hold {
            if guard.is_none() {
                let (sender, receiver) = channel::<()>();
                std::thread::Builder::new()
                    .name("misty-keep-awake".into())
                    .spawn(move || {
                        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
                        let _ = receiver.recv();
                        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
                    })
                    .map_err(|error| format!("keep_awake_unavailable: {error}"))?;
                *guard = Some(sender);
            }
        } else {
            guard.take();
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::os::unix::process::CommandExt as _;
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;

    static HOLD: Mutex<Option<Child>> = Mutex::new(None);

    pub fn set(hold: bool) -> Result<(), String> {
        let mut guard = HOLD.lock().map_err(|_| "keep_awake_unavailable")?;
        if hold {
            let alive = guard
                .as_mut()
                .is_some_and(|child| matches!(child.try_wait(), Ok(None)));
            if !alive {
                // `tail --pid` ends the hold with Misty, even when Misty crashes.
                let child = Command::new("systemd-inhibit")
                    .args(["--what=idle:sleep", "--who=Misty", "--mode=block"])
                    .args(["--why=An agent is working", "tail", "-f", "/dev/null"])
                    .arg(format!("--pid={}", std::process::id()))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .process_group(0)
                    .spawn()
                    .map_err(|error| format!("keep_awake_unavailable: {error}"))?;
                *guard = Some(child);
            }
        } else if let Some(mut child) = guard.take() {
            // SAFETY: the child leads its own group and hasn't been waited for, so the id is still its own.
            unsafe { libc::kill(-(child.id() as i32), libc::SIGTERM) };
            let _ = child.wait();
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::platform::set;

    #[test]
    fn holds_and_releases_without_leaking_the_assertion() {
        set(true).unwrap();
        set(true).unwrap();
        set(false).unwrap();
        set(false).unwrap();
    }
}
