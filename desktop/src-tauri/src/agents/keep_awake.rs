use std::sync::Mutex;
use std::time::Duration;
use tauri::{Emitter, Manager};

use crate::agents::run_control::tool_gate::agent_settings;
use crate::app::runtime::MistyRuntime;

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

// An explicit user hold is kept apart from the agents' own, and expires in the
// native process even if the webview sleeps.
#[derive(Clone, Default)]
struct Requests {
    agents: bool,
    manual: bool,
    until: Option<i64>,
}

impl Requests {
    fn status(&self) -> AwakeStatus {
        AwakeStatus {
            active: self.manual || self.agents,
            manual: self.manual,
            until: self.until,
        }
    }

    fn update(&mut self, agents: bool, manual: Option<Manual>) {
        self.agents = agents;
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
    agents: false,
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

/// Whether an agent is working here and the person lets that keep the computer awake.
fn wanted_by_agents(app: &tauri::AppHandle) -> bool {
    crate::engines::runs::any_working()
        && agent_settings(&app.state::<MistyRuntime>().environment.store()).keep_awake
            != Some(false)
}

/// Looks again at the runs, after one started, paused or ended.
pub(crate) fn runs_changed(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = change(&app, |requests| requests.agents = wanted_by_agents(&app));
    });
}

#[tauri::command]
pub async fn power_keep_awake(
    app: tauri::AppHandle,
    manual: Option<Manual>,
) -> Result<AwakeStatus, String> {
    let status = change(&app, |requests| {
        requests.update(wanted_by_agents(&app), manual)
    })?;
    if let (Some(_), Some(until)) = (manual, status.until) {
        tauri::async_runtime::spawn(async move {
            let left = (until - chrono::Utc::now().timestamp_millis()).max(0);
            tokio::time::sleep(Duration::from_millis(left as u64)).await;
            let _ = change(&app, |requests| requests.expire(until));
        });
    }
    Ok(status)
}

#[cfg(test)]
mod request_tests {
    use super::{Manual, Requests};

    #[test]
    fn an_expired_timer_does_not_release_a_working_agent() {
        let mut requests = Requests::default();
        requests.update(true, Some(Manual::Hour));
        let until = requests.until.unwrap();
        requests.expire(until);
        assert!(requests.status().active);
        assert!(!requests.status().manual);
        requests.update(false, None);
        assert!(!requests.status().active);
    }

    #[test]
    fn expired_timer_cannot_cancel_a_later_user_hold() {
        let mut requests = Requests::default();
        requests.update(false, Some(Manual::Minutes15));
        let old = requests.until.unwrap();
        requests.update(false, Some(Manual::UntilQuit));
        requests.expire(old);
        assert!(requests.status().manual);
        requests.update(false, Some(Manual::Stop));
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
