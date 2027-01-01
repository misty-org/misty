//! What an agent does with a simulator beyond looking, tapping and typing: apps, buttons, permissions, logs.
//!
//! Only simulators and emulators of this computer. A real phone plugged into it is never touched.

use std::io::Read as _;
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{json, Value};

use super::dispatch::str_field;
use super::{HostMcpRun, HostMcpServer};
use crate::host::terminal::noninteractive_process;
use crate::tools::DeviceStep;

const MOST_OUTPUT: u64 = 8 * 1024 * 1024;

/// Runs one tool and gives what it printed. One that hangs is ended.
fn run(program: &str, words: &[&str]) -> Result<String, String> {
    let missing = match program {
        "xcrun" => "Xcode's command line tools aren't installed on this computer.",
        "idb" => {
            "This needs `idb`, which isn't installed on this computer. Ask the owner to install it."
        }
        _ => "This needs Android's `adb`, which isn't installed on this computer.",
    };
    let mut child = noninteractive_process::command(program)
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| missing.to_owned())?;
    type Pipe = Box<dyn std::io::Read + Send>;
    let heard = |pipe: Option<Pipe>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.by_ref().take(MOST_OUTPUT).read_to_end(&mut bytes);
                // What is over the limit still has to be taken, or the tool never ends.
                let _ = std::io::copy(&mut pipe, &mut std::io::sink());
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let said = heard(child.stdout.take().map(|pipe| Box::new(pipe) as Pipe));
    let wrong = heard(child.stderr.take().map(|pipe| Box::new(pipe) as Pipe));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if started.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("The simulator didn't answer in time.".to_owned());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let said = said.join().unwrap_or_default();
    if status.success() {
        return Ok(said);
    }
    let wrong = wrong.join().unwrap_or_default();
    let why = if wrong.trim().is_empty() { said } else { wrong };
    Err(why.trim().chars().take(600).collect())
}

fn simctl(words: &[&str]) -> Result<String, String> {
    let mut all = vec!["simctl"];
    all.extend_from_slice(words);
    run("xcrun", &all)
}

fn adb(id: &str, words: &[&str]) -> Result<String, String> {
    let mut all = vec!["-s", id];
    all.extend_from_slice(words);
    run("adb", &all)
}

#[derive(Debug, PartialEq, Eq)]
enum Target {
    Ios(String),
    Android(String),
}

const WHICH: &str = "Say which one with udid. device_list names them.";

fn emulator(id: &str) -> bool {
    id.strip_prefix("emulator-")
        .is_some_and(|port| port.parse::<u16>().is_ok())
}

/// A notification on the simulator. iOS gives it to the app; Android shows it under the shell's own name.
fn push(target: &Target, args: &Value) -> Result<Value, String> {
    let app = app_id(args)?;
    let (title, body) = (
        str_field(args, "title").trim(),
        str_field(args, "body").trim(),
    );
    let plain = |text: &str, most: usize| text.len() <= most && !text.contains(char::is_control);
    if title.is_empty() || !plain(title, 512) || !plain(body, 2048) {
        return Err("Give a title and a body of one line each.".to_owned());
    }
    match target {
        Target::Ios(id) => {
            let alert = json!({ "title": title, "body": body });
            let asked = json!({ "aps": { "alert": alert, "sound": "default" } });
            let name = format!("misty-push-{}.apns", uuid::Uuid::new_v4().simple());
            let file = std::env::temp_dir().join(name);
            misty_core::files::fs::write(&file, asked.to_string()).map_err(|e| e.to_string())?;
            let sent = simctl(&["push", id, app, &file.to_string_lossy()]);
            let _ = misty_core::files::fs::remove_file(&file);
            sent?;
        }
        Target::Android(id) => {
            // The words go through the emulator's shell, so a quote in them must not end them.
            let quoted = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
            let (title, body) = (quoted(title), quoted(body));
            adb(
                id,
                &[
                    "shell",
                    "cmd",
                    "notification",
                    "post",
                    "-t",
                    &title,
                    "misty_push",
                    &body,
                ],
            )?;
        }
    }
    Ok(json!({ "sent": true }))
}

/// The simulator a step means. Without an ID it is the only one that runs.
fn target(args: &Value) -> Result<Target, String> {
    let id = str_field(args, "udid").trim();
    if emulator(id) {
        return Ok(Target::Android(id.to_owned()));
    }
    if uuid::Uuid::parse_str(id).is_ok() && id.len() == 36 {
        return Ok(Target::Ios(id.to_owned()));
    }
    if !id.is_empty() && id != "booted" {
        return Err(format!("That isn't a simulator of this computer. {WHICH}"));
    }
    let platform = str_field(args, "platform");
    let ios = if platform == "android" {
        Vec::new()
    } else {
        simctl(&["list", "devices", "booted", "-j"])
            .map(|list| booted(&list))
            .unwrap_or_default()
    };
    let android = if platform == "ios" {
        Vec::new()
    } else {
        run("adb", &["devices"])
            .map(|list| emulators(&list))
            .unwrap_or_default()
    };
    match (&ios[..], &android[..]) {
        ([one], []) => Ok(Target::Ios(one.clone())),
        ([], [one]) => Ok(Target::Android(one.clone())),
        ([], []) => Err("No simulator is running. Start one with device_boot.".to_owned()),
        _ => Err(format!("More than one simulator is running. {WHICH}")),
    }
}

fn booted(list: &str) -> Vec<String> {
    let list: Value = serde_json::from_str(list).unwrap_or_default();
    list["devices"]
        .as_object()
        .into_iter()
        .flat_map(|systems| systems.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter(|device| device["state"] == "Booted")
        .filter_map(|device| device["udid"].as_str().map(str::to_owned))
        .collect()
}

fn emulators(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(id, state)| emulator(id) && state.trim() == "device")
        .map(|(id, _)| id.to_owned())
        .collect()
}

/// An app's ID, which goes on a command line and, on Android, through a shell.
fn app_id(args: &Value) -> Result<&str, String> {
    let id = str_field(args, "appId").trim();
    let fits = !id.is_empty()
        && id.len() <= 200
        && id.starts_with(|first: char| first.is_ascii_alphabetic())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if fits {
        Ok(id)
    } else {
        Err("Say which app with appId, such as com.example.app. device_apps lists them.".to_owned())
    }
}

fn number(args: &Value, name: &str) -> Result<f64, String> {
    args[name]
        .as_f64()
        .filter(|number| number.is_finite())
        .ok_or_else(|| format!("Say {name} as a number."))
}

impl HostMcpServer {
    pub(super) fn exec_device_step(
        &self,
        config: &HostMcpRun,
        step: DeviceStep,
        args: &Value,
    ) -> Result<Value, String> {
        let target = target(args)?;
        let mut answer = match step {
            DeviceStep::Install => self.install_app(config, &target, str_field(args, "path"))?,
            DeviceStep::Uninstall => {
                let app = app_id(args)?;
                match &target {
                    Target::Ios(id) => simctl(&["uninstall", id, app])?,
                    Target::Android(id) => adb(id, &["uninstall", app])?,
                };
                json!({ "removed": app })
            }
            DeviceStep::Apps => json!({ "apps": apps(&target)? }),
            DeviceStep::Launch => launch(&target, app_id(args)?, &args["argv"])?,
            DeviceStep::Stop => {
                let app = app_id(args)?;
                match &target {
                    Target::Ios(id) => simctl(&["terminate", id, app])?,
                    Target::Android(id) => adb(id, &["shell", "am", "force-stop", app])?,
                };
                json!({ "stopped": app })
            }
            DeviceStep::Inspect => json!({ "elements": elements(&target)? }),
            DeviceStep::Press => press(&target, str_field(args, "button"))?,
            DeviceStep::Gesture => gesture(&target, args)?,
            DeviceStep::Permit => permit(&target, args)?,
            DeviceStep::Appearance => {
                let scheme = match str_field(args, "colorScheme") {
                    scheme @ ("light" | "dark") => scheme,
                    _ => return Err("Say light or dark with colorScheme.".to_owned()),
                };
                match &target {
                    Target::Ios(id) => simctl(&["ui", id, "appearance", scheme])?,
                    Target::Android(id) => {
                        let night = if scheme == "dark" { "yes" } else { "no" };
                        adb(id, &["shell", "cmd", "uimode", "night", night])?
                    }
                };
                json!({ "colorScheme": scheme })
            }
            DeviceStep::Location => {
                let (lat, lon) = (number(args, "latitude")?, number(args, "longitude")?);
                match &target {
                    Target::Ios(id) => simctl(&["location", id, "set", &format!("{lat},{lon}")])?,
                    Target::Android(id) => adb(
                        id,
                        &["emu", "geo", "fix", &lon.to_string(), &lat.to_string()],
                    )?,
                };
                json!({ "latitude": lat, "longitude": lon })
            }
            DeviceStep::Push => push(&target, args)?,
            DeviceStep::Logs => json!({ "lines": logs(&target, args)? }),
            DeviceStep::Shutdown => {
                match &target {
                    Target::Ios(id) => simctl(&["shutdown", id])?,
                    Target::Android(id) => adb(id, &["emu", "kill"])?,
                };
                json!({ "shutDown": true })
            }
        };
        let (Target::Ios(id) | Target::Android(id)) = target;
        answer["udid"] = json!(id);
        Ok(answer)
    }

    fn install_app(
        &self,
        config: &HostMcpRun,
        target: &Target,
        path: &str,
    ) -> Result<Value, String> {
        let app = self.resolve_read_path(config, path)?;
        let ending = app
            .extension()
            .and_then(|ending| ending.to_str())
            .unwrap_or("");
        let shown = app.to_string_lossy();
        match (target, ending) {
            (Target::Ios(id), "app") if app.is_dir() => simctl(&["install", id, &shown])?,
            (Target::Android(id), "apk") if app.is_file() => adb(id, &["install", "-r", &shown])?,
            (Target::Ios(_), _) => {
                return Err(
                    "An iOS Simulator takes a .app folder that was built for it.".to_owned(),
                )
            }
            (Target::Android(_), _) => {
                return Err("An Android emulator takes an .apk file.".to_owned())
            }
        };
        Ok(json!({ "installed": shown }))
    }
}

fn apps(target: &Target) -> Result<Vec<Value>, String> {
    Ok(match target {
        // The list is in Apple's old text format, where each app starts with its ID and names itself further in.
        Target::Ios(id) => ios_apps(&simctl(&["listapps", id])?),
        Target::Android(id) => adb(id, &["shell", "pm", "list", "packages", "-3"])?
            .lines()
            .filter_map(|line| line.trim().strip_prefix("package:"))
            .map(|app| json!({ "appId": app }))
            .collect(),
    })
}

fn ios_apps(list: &str) -> Vec<Value> {
    static FIELD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"^\s*(CFBundleIdentifier|CFBundleDisplayName|ApplicationType)\s*=\s*"?([^";]*)"?;"#,
        )
        .expect("a valid pattern")
    });
    let mut apps: Vec<Value> = Vec::new();
    let mut app = json!({});
    for line in list.lines() {
        if let Some(found) = FIELD.captures(line) {
            let name = match &found[1] {
                "CFBundleIdentifier" => "appId",
                "CFBundleDisplayName" => "name",
                _ => "type",
            };
            app[name] = json!(&found[2]);
        } else if line.starts_with("    }") && !line.starts_with("     ") {
            let app = std::mem::replace(&mut app, json!({}));
            if app["appId"].is_string() {
                apps.push(app);
            }
        }
    }
    apps
}

fn launch(target: &Target, app: &str, argv: &Value) -> Result<Value, String> {
    match target {
        Target::Ios(id) => {
            let mut words = vec!["launch", "--terminate-running-process", id, app];
            words.extend(
                argv.as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str),
            );
            simctl(&words)?;
        }
        Target::Android(id) => {
            adb(id, &["shell", "am", "force-stop", app])?;
            let said = adb(
                id,
                &[
                    "shell",
                    "monkey",
                    "-p",
                    app,
                    "-c",
                    "android.intent.category.LAUNCHER",
                    "1",
                ],
            )?;
            if said.contains("No activities found") {
                return Err("That app has nothing to start. device_apps lists the apps.".to_owned());
            }
        }
    }
    Ok(json!({ "launched": app }))
}

/// What is on the screen, with the middle of each thing to tap.
fn elements(target: &Target) -> Result<Vec<Value>, String> {
    let found = match target {
        Target::Ios(id) => ios_elements(&run("idb", &["ui", "describe-all", "--udid", id])?),
        Target::Android(id) => {
            android_elements(&adb(id, &["exec-out", "uiautomator", "dump", "/dev/tty"])?)
        }
    };
    Ok(found.into_iter().take(400).collect())
}

fn ios_elements(list: &str) -> Vec<Value> {
    let list: Value = serde_json::from_str(list).unwrap_or_default();
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let at = |name: &str| one["frame"][name].as_f64();
            let (x, y, width, height) = (at("x")?, at("y")?, at("width")?, at("height")?);
            Some(json!({
                "type": one["type"],
                "label": one["AXLabel"],
                "value": one["AXValue"],
                "enabled": one["enabled"],
                "x": (x + width / 2.0).round(),
                "y": (y + height / 2.0).round(),
                "width": width.round(),
                "height": height.round(),
            }))
        })
        .collect()
}

fn android_elements(screen: &str) -> Vec<Value> {
    static NODE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<node ([^>]*)>").expect("a valid pattern"));
    static PART: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"([a-z-]+)="([^"]*)""#).expect("a valid pattern"));
    static PLACE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]$").expect("a valid pattern")
    });
    let plain = |text: &str| {
        text.replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    };
    NODE.captures_iter(screen)
        .filter_map(|node| {
            let parts: std::collections::HashMap<String, String> = PART
                .captures_iter(&node[1])
                .map(|part| (part[1].to_owned(), plain(&part[2])))
                .collect();
            let of = |name: &str| parts.get(name).map_or("", String::as_str);
            let place = PLACE.captures(of("bounds"))?;
            let at = |index: usize| place[index].parse::<i64>().unwrap_or(0);
            let (left, top, right, bottom) = (at(1), at(2), at(3), at(4));
            let label = match of("text") {
                "" => of("content-desc"),
                text => text,
            };
            let clickable = of("clickable") == "true";
            if label.is_empty() && !clickable {
                return None;
            }
            // What is typed in a password field is drawn as dots, and stays out of here too.
            let label = if of("password") == "true" {
                "password field"
            } else {
                label
            };
            Some(json!({
                "type": of("class").rsplit('.').next().unwrap_or(""),
                "label": label,
                "id": of("resource-id"),
                "enabled": of("enabled") == "true",
                "clickable": clickable,
                "x": (left + right) / 2,
                "y": (top + bottom) / 2,
                "width": right - left,
                "height": bottom - top,
            }))
        })
        .collect()
}

fn press(target: &Target, button: &str) -> Result<Value, String> {
    let no = || format!("This simulator has no {button} button that an agent can press.");
    match target {
        Target::Ios(id) => {
            let words = match button {
                "home" => ["button", "HOME"],
                "lock" => ["button", "LOCK"],
                "side" => ["button", "SIDE_BUTTON"],
                "siri" => ["button", "SIRI"],
                "enter" => ["key", "40"],
                "delete" => ["key", "42"],
                _ => return Err(no()),
            };
            run("idb", &["ui", words[0], "--udid", id, words[1]])?;
        }
        Target::Android(id) => {
            let key = match button {
                "home" => "KEYCODE_HOME",
                "lock" | "side" => "KEYCODE_POWER",
                "back" => "KEYCODE_BACK",
                "recents" => "KEYCODE_APP_SWITCH",
                "volume_up" => "KEYCODE_VOLUME_UP",
                "volume_down" => "KEYCODE_VOLUME_DOWN",
                "enter" => "KEYCODE_ENTER",
                "delete" => "KEYCODE_DEL",
                _ => return Err(no()),
            };
            adb(id, &["shell", "input", "keyevent", key])?;
        }
    }
    Ok(json!({ "pressed": button }))
}

fn gesture(target: &Target, args: &Value) -> Result<Value, String> {
    let points: Vec<(i64, i64)> = args["points"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|point| Some((point["x"].as_f64()? as i64, point["y"].as_f64()? as i64)))
        .filter(|(x, y)| *x >= 0 && *y >= 0)
        .collect();
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Err("Say where the finger goes with points.".to_owned());
    };
    let most = args["durationMs"].as_u64().unwrap_or(400).clamp(50, 5_000);
    match target {
        Target::Ios(id) => {
            if points.len() > 2 {
                return Err(
                    "On an iOS Simulator a gesture goes from one point to one other. Give two points."
                        .to_owned(),
                );
            }
            let seconds = format!("{:.2}", most as f64 / 1000.0);
            let places = [first.0, first.1, last.0, last.1].map(|place| place.to_string());
            let mut words = vec!["ui", "swipe", "--udid", id, "--duration", &seconds];
            words.extend(places.iter().map(String::as_str));
            run("idb", &words)?;
        }
        Target::Android(id) => {
            let pause = Duration::from_millis(most / points.len() as u64);
            let touch = |what: &str, (x, y): (i64, i64)| {
                let (x, y) = (x.to_string(), y.to_string());
                adb(id, &["shell", "input", "motionevent", what, &x, &y])
            };
            touch("DOWN", *first)?;
            let mut moved = Ok(());
            for point in &points[1..] {
                std::thread::sleep(pause);
                moved = touch("MOVE", *point).map(|_| ());
                if moved.is_err() {
                    break;
                }
            }
            // The finger never stays down, whatever went wrong on the way.
            let lifted = touch("UP", *last).map(|_| ());
            moved.and(lifted)?;
        }
    }
    Ok(json!({ "points": points.len() }))
}

fn permit(target: &Target, args: &Value) -> Result<Value, String> {
    let (app, op, service) = (
        app_id(args)?,
        str_field(args, "op"),
        str_field(args, "service").trim(),
    );
    let fits = !service.is_empty()
        && service
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !service.starts_with('-');
    if !fits {
        return Err("Say which permission with service, such as photos.".to_owned());
    }
    match (target, op) {
        (Target::Ios(id), "grant" | "revoke" | "reset") => {
            simctl(&["privacy", id, op, service, app])?
        }
        (Target::Android(id), "grant" | "revoke") => adb(id, &["shell", "pm", op, app, service])?,
        (Target::Android(_), "reset") => {
            return Err("Android resets every app at once. Use revoke for this one.".to_owned())
        }
        _ => return Err("Say what to do with op: grant, revoke or reset.".to_owned()),
    };
    Ok(json!({ "appId": app, "service": service, "op": op }))
}

fn logs(target: &Target, args: &Value) -> Result<Vec<String>, String> {
    let most = args["limit"].as_u64().unwrap_or(100).clamp(1, 1_000) as usize;
    let app = if str_field(args, "appId").trim().is_empty() {
        None
    } else {
        Some(app_id(args)?)
    };
    let said = match target {
        Target::Ios(id) => {
            let mut words = vec![
                "spawn", id, "log", "show", "--last", "3m", "--style", "compact",
            ];
            let mut only = String::new();
            if let Some(app) = app {
                let folder = simctl(&["get_app_container", id, app, "app"])?;
                // The folder is Apple's own path, and a quote in it would end the filter's text.
                only = format!(
                    "processImagePath BEGINSWITH \"{}\"",
                    folder.trim().replace(['"', '\\'], "")
                );
            }
            if !only.is_empty() {
                words.extend(["--predicate", &only]);
            }
            simctl(&words)?
        }
        Target::Android(id) => {
            let pid = match app {
                Some(app) => {
                    let pid = adb(id, &["shell", "pidof", app]).unwrap_or_default();
                    let pid = pid.split_whitespace().next().unwrap_or("").to_owned();
                    if pid.is_empty() {
                        return Err(
                            "That app isn't running. Start it with device_launch.".to_owned()
                        );
                    }
                    format!("--pid={pid}")
                }
                None => String::new(),
            };
            let mut words = vec!["logcat", "-d", "-t", "2000"];
            if !pid.is_empty() {
                words.push(&pid);
            }
            adb(id, &words)?
        }
    };
    Ok(newest(&said, str_field(args, "query"), most))
}

/// The last lines that hold some words.
fn newest(said: &str, query: &str, most: usize) -> Vec<String> {
    let query = query.trim().to_lowercase();
    let mut lines: Vec<String> = said
        .lines()
        .rev()
        .filter(|line| query.is_empty() || line.to_lowercase().contains(&query))
        .take(most)
        .map(|line| line.chars().take(500).collect())
        .collect();
    lines.reverse();
    lines
}

#[cfg(test)]
#[path = "mcp_device_tests.rs"]
mod tests;
