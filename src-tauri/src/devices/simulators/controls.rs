// Adapted from Orca's emulator/{android/android-input-commands,
// android/android-input-mapping,backends/ios-emulator-backend}.ts.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::timeout};

const TARGET: &str = "Select a running local simulator and try again.";
const TOOL: &str =
    "The simulator tool is unavailable. Check your installation and refresh devices.";
const FAILED: &str = "The device rejected the control. Refresh devices and try again.";

#[derive(Debug, PartialEq, Eq)]
enum Control {
    Home,
    Portrait,
    Landscape,
    Automatic,
}

pub(super) fn android_id(id: &str) -> bool {
    id.strip_prefix("emulator-").is_some_and(|suffix| {
        suffix.bytes().all(|b| b.is_ascii_digit())
            && suffix
                .parse::<u16>()
                .is_ok_and(|port| port > 0 && port.to_string() == suffix)
    })
}

pub(super) fn ios_id(id: &str) -> bool {
    id.len() == 36 && uuid::Uuid::parse_str(id).is_ok()
}

fn control(platform: &str, id: &str, action: &str, value: Option<&str>) -> Result<Control, String> {
    match platform {
        "ios_simulator" if ios_id(id) => {}
        "android_emulator" if android_id(id) => {}
        _ => return Err(TARGET.into()),
    }
    match (action, value) {
        ("home", None) => Ok(Control::Home),
        ("rotate", Some("portrait")) => Ok(Control::Portrait),
        ("rotate", Some("landscape_left")) => Ok(Control::Landscape),
        ("rotate", Some("automatic")) if platform == "android_emulator" => Ok(Control::Automatic),
        _ => Err("Choose a supported simulator control.".into()),
    }
}

// Fixed local tool names only. Never resolve a helper relative to a repository
// or through a project's node_modules. No package runner or automatic install.
pub(super) fn local_tool(name: &str) -> Option<PathBuf> {
    let raw = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = std::env::split_paths(&raw)
        .filter(|path| path.is_absolute() && !path.iter().any(|segment| segment == "node_modules"))
        .collect();
    if cfg!(target_os = "macos") {
        paths.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    let joined = std::env::join_paths(paths).ok()?;
    which::which_in(name, Some(joined), std::env::temp_dir())
        .ok()
        .filter(|path| path.is_absolute())
}

#[cfg(target_os = "macos")]
pub(super) fn ios_available() -> bool {
    super::serve_sim::is_available()
}

pub(super) fn command(program: &Path, args: &[&str]) -> Result<Command, String> {
    let mut child = Command::new(program);
    child
        .args(args)
        .current_dir(program.parent().ok_or(TOOL)?)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .env_remove("ANDROID_SERIAL")
        .env_remove("ADB_SERVER_SOCKET")
        .env_remove("ANDROID_ADB_SERVER_ADDRESS")
        .env_remove("ANDROID_ADB_SERVER_PORT")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    Ok(child)
}

pub(super) async fn invoke(program: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    use tokio::io::AsyncReadExt;
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut child = command(program, args)?
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| TOOL)?;
    timeout(Duration::from_secs(12), async {
        let mut bytes = Vec::new();
        child
            .stdout
            .take()
            .ok_or(TOOL)?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| FAILED)?;
        if bytes.len() as u64 > LIMIT || !child.wait().await.map_err(|_| FAILED)?.success() {
            return Err(FAILED.into());
        }
        Ok(bytes)
    })
    .await
    .map_err(|_| "The simulator control timed out.")?
}

#[cfg(any(target_os = "macos", test))]
fn ios_args<'a>(id: &'a str, control: &Control) -> Result<[&'a str; 4], String> {
    let (action, value) = match control {
        Control::Home => ("button", "home"),
        Control::Portrait => ("rotate", "portrait"),
        Control::Landscape => ("rotate", "landscape_left"),
        Control::Automatic => return Err(FAILED.into()),
    };
    Ok([action, value, "-d", id])
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn check_ios(bytes: &[u8], id: &str) -> Result<(), String> {
    let rows = super::ios_simulators(bytes, false)?;
    if rows.iter().any(|row| row.id == id && row.state == "booted") {
        Ok(())
    } else {
        Err(TARGET.into())
    }
}

#[cfg(target_os = "macos")]
async fn ios(id: &str, control: Control) -> Result<(), String> {
    if !super::serve_sim::is_available() {
        return Err(TOOL.into());
    }
    // A UUID obtained elsewhere is insufficient. Recheck CoreSimulator,
    // independent of the webview's device type and displayed inventory.
    let inventory = invoke(
        Path::new("/usr/bin/xcrun"),
        &["simctl", "list", "devices", "--json"],
    )
    .await?;
    check_ios(&inventory, id)?;
    super::serve_sim::run(&ios_args(id, &control)?, Duration::from_secs(12))
        .await
        .map_err(|_| FAILED.to_owned())?;
    Ok(())
}

const ROTATE_LOCK: &[&str] = &["settings", "put", "system", "accelerometer_rotation", "0"];
const ROTATE_AUTO: &[&str] = &["settings", "put", "system", "accelerometer_rotation", "1"];
const READ_LOCK: &[&str] = &["settings", "get", "system", "accelerometer_rotation"];
const CHECK_EMULATOR: &[&str] = &["getprop", "ro.kernel.qemu"];

fn android_command(control: &Control) -> &'static [&'static str] {
    match control {
        Control::Home => &["input", "keyevent", "3"],
        Control::Portrait => &["settings", "put", "system", "user_rotation", "0"],
        Control::Landscape => &["settings", "put", "system", "user_rotation", "1"],
        Control::Automatic => ROTATE_AUTO,
    }
}

async fn adb(tool: &Path, selector: &str, id: &str, args: &[&str]) -> Result<String, String> {
    let mut words = vec![selector, id, "shell"];
    words.extend_from_slice(args);
    let result = String::from_utf8(invoke(tool, &words).await?).map_err(|_| FAILED)?;
    if result.trim_start().starts_with("Error") || result.contains("Exception") {
        return Err(FAILED.into());
    }
    Ok(result.trim().to_string())
}

// Orca locks the accelerometer before setting orientation. Only undo a lock
// added by this request if the second command fails. Auto-rotate is explicit.
async fn android<F, Fut>(control: Control, mut run: F) -> Result<(), String>
where
    F: FnMut(&'static [&'static str]) -> Fut,
    Fut: std::future::Future<Output = Result<String, String>>,
{
    if run(CHECK_EMULATOR).await? != "1" {
        return Err(TARGET.into());
    }
    let lock = matches!(control, Control::Portrait | Control::Landscape)
        && match run(READ_LOCK).await?.as_str() {
            "1" => true,
            "0" => false,
            _ => return Err(FAILED.into()),
        };
    if lock {
        run(ROTATE_LOCK).await?;
    }
    if let Err(error) = run(android_command(&control)).await {
        if lock && run(ROTATE_AUTO).await.is_err() {
            return Err("Rotation failed. Check auto-rotate on the emulator.".into());
        }
        return Err(error);
    }
    Ok(())
}

pub(super) async fn run(
    platform: &str,
    id: &str,
    action: &str,
    value: Option<&str>,
    transport_id: Option<u32>,
) -> Result<String, String> {
    let control = control(platform, id, action, value)?;
    if platform == "android_emulator" {
        let tool = local_tool("adb").ok_or(TOOL)?;
        if let Some(transport) = transport_id {
            let target = super::stream::verify_serial(&tool, id, transport).await?;
            android(control, |args| adb(&tool, "-t", &target, args)).await?;
        } else {
            android(control, |args| adb(&tool, "-s", id, args)).await?;
        }
    } else {
        #[cfg(target_os = "macos")]
        ios(id, control).await?;
        #[cfg(not(target_os = "macos"))]
        return Err(TOOL.into());
    }
    Ok("ok".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;

    const IOS: &str = "1AC979CB-8AB3-43F8-8348-60101F258309";

    #[test]
    fn rejects_physical_remote_unscoped_and_arbitrary_controls() {
        for (platform, id) in [
            ("android_physical", "emulator-5554"),
            ("ios_physical", IOS),
            ("android_emulator", "local-phone"),
            ("android_emulator", "emulator-"),
            ("android_emulator", "emulator-0"),
            ("android_emulator", "emulator-99999"),
            ("android_emulator", "emulator-5554:123"),
            ("android_emulator", "127.0.0.1:5555"),
            ("android_emulator", "emulator-00042"),
            ("ios_simulator", "booted"),
            ("ios_simulator", "--help"),
        ] {
            assert!(control(platform, id, "home", None).is_err());
            assert!(control(platform, id, "rotate", Some("portrait")).is_err());
        }
        assert_eq!(
            control("ios_simulator", IOS, "home", None),
            Ok(Control::Home)
        );
        assert!(control("ios_simulator", IOS, "home", Some("other")).is_err());
        assert!(control("ios_simulator", IOS, "rotate", Some("automatic")).is_err());
        assert!(control(
            "android_emulator",
            "emulator-5554",
            "rotate",
            Some("1; anything")
        )
        .is_err());
        assert!(control("android_emulator", "emulator-5554", "type", Some("any")).is_err());
    }

    #[test]
    fn ios_requires_the_same_booted_simulator_and_pins_serve_sim_args() {
        let bytes=br#"{"devices":{"iOS-18-2":[{"udid":"1AC979CB-8AB3-43F8-8348-60101F258309","name":"Phone","state":"Booted"},{"udid":"two","name":"Tablet","state":"Shutdown"}]}}"#;
        assert!(check_ios(bytes, IOS).is_ok());
        assert!(check_ios(bytes, "two").is_err());
        assert!(check_ios(bytes, "other").is_err());
        assert_eq!(
            ios_args(IOS, &Control::Home).unwrap(),
            ["button", "home", "-d", IOS]
        );
        assert_eq!(
            ios_args(IOS, &Control::Landscape).unwrap(),
            ["rotate", "landscape_left", "-d", IOS]
        );
        assert_eq!(
            ios_args(IOS, &Control::Portrait).unwrap(),
            ["rotate", "portrait", "-d", IOS]
        );
        assert!(ios_args(IOS, &Control::Automatic).is_err());
    }

    #[tokio::test]
    async fn android_checks_emulation_and_pins_home_and_orientation() {
        let mut rejected = vec![];
        let result = android(Control::Home, |args| {
            rejected.push(args);
            ready(Ok("0".into()))
        })
        .await;
        assert!(result.is_err());
        assert_eq!(rejected, vec![CHECK_EMULATOR]);
        for (action, expected) in [
            (
                Control::Home,
                vec![CHECK_EMULATOR, &["input", "keyevent", "3"][..]],
            ),
            (
                Control::Landscape,
                vec![
                    CHECK_EMULATOR,
                    READ_LOCK,
                    ROTATE_LOCK,
                    &["settings", "put", "system", "user_rotation", "1"][..],
                ],
            ),
            (
                Control::Portrait,
                vec![
                    CHECK_EMULATOR,
                    READ_LOCK,
                    ROTATE_LOCK,
                    &["settings", "put", "system", "user_rotation", "0"][..],
                ],
            ),
            (Control::Automatic, vec![CHECK_EMULATOR, ROTATE_AUTO]),
        ] {
            let mut calls = vec![];
            android(action, |args| {
                calls.push(args);
                ready(Ok("1".into()))
            })
            .await
            .unwrap();
            assert_eq!(calls, expected);
        }
    }

    #[tokio::test]
    async fn android_restores_only_its_own_auto_rotation_change_on_failure() {
        for was_auto in ["0", "1"] {
            let mut calls = vec![];
            let result = android(Control::Landscape, |args| {
                calls.push(args);
                ready(if args == READ_LOCK {
                    Ok(was_auto.into())
                } else if args == android_command(&Control::Landscape) {
                    Err("refused".into())
                } else {
                    Ok("1".into())
                })
            })
            .await;
            assert!(result.is_err());
            assert_eq!(calls.contains(&ROTATE_AUTO), was_auto == "1");
            assert_eq!(calls.contains(&ROTATE_LOCK), was_auto == "1");
        }
    }
}
