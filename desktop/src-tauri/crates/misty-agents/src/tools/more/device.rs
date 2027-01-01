//! Simulators and emulators, beyond looking, tapping and typing.

use serde_json::{json, Value};

use super::row;
use crate::tools::action_id::ActionId;
use crate::tools::catalog::{ActionExecution, ActionHome, ActionSpec, ReadSensitivity};

steps! {
    /// Every `device.*` step of `more`, carried out in the background program.
    DeviceStep {
        Install => ("device", "install"),
        Uninstall => ("device", "uninstall"),
        Apps => ("device", "apps"),
        Launch => ("device", "launch"),
        Stop => ("device", "stop"),
        Inspect => ("device", "inspect"),
        Press => ("device", "press"),
        Gesture => ("device", "gesture"),
        Permit => ("device", "permit"),
        Appearance => ("device", "appearance"),
        Location => ("device", "location"),
        Logs => ("device", "logs"),
        Shutdown => ("device", "shutdown"),
        Push => ("device", "push"),
    }
}

const fn step(step: DeviceStep, title: &'static str, summary: &'static str) -> ActionSpec {
    row(
        ActionId::DeviceStep(step),
        step.names(),
        title,
        summary,
        ActionHome::Host,
        ActionExecution::HostLocal,
    )
}

pub(super) const SPECS: &[ActionSpec] = {
    use DeviceStep::*;
    use ReadSensitivity::{Outside, Private};
    &[
        step(Install, "Install app on simulator", "Install an app that was built here: a .app folder on an iOS Simulator, or an .apk on an Android emulator").repeats().takes(&["udid", "platform", "path"], &["path"]),
        step(Uninstall, "Remove app from simulator", "Take an app and its data off a simulator").repeats().takes(&["udid", "platform", "appId"], &["appId"]),
        step(Apps, "List simulator apps", "List the apps installed on a simulator").looks(Private).takes(&["udid", "platform"], &[]),
        step(Launch, "Start app on simulator", "Start an app on a simulator, after ending it first if it runs").takes(&["udid", "platform", "appId", "argv"], &["appId"]),
        step(Stop, "Stop app on simulator", "End an app on a simulator").repeats().takes(&["udid", "platform", "appId"], &["appId"]),
        step(Inspect, "Inspect simulator screen", "List what is on a simulator's screen, with names and places, so it can be tapped without guessing").looks(Outside).takes(&["udid", "platform"], &[]),
        step(Press, "Press device button", "Press a hardware button or a key").takes(&["udid", "platform", "button"], &["button"]),
        step(Gesture, "Draw gesture", "Move a finger along points. An iOS Simulator takes two points").takes(&["udid", "platform", "points", "durationMs"], &["points"]),
        step(Permit, "Set app's permission", "Allow, refuse or reset what an app on a simulator may use, such as photos or the camera").repeats().takes(&["udid", "platform", "appId", "op", "service"], &["appId", "op", "service"]),
        step(Appearance, "Set simulator appearance", "Switch a simulator between light and dark").repeats().takes(&["udid", "platform", "colorScheme"], &["colorScheme"]),
        step(Location, "Set simulator location", "Say where a simulator is").repeats().takes(&["udid", "platform", "latitude", "longitude"], &["latitude", "longitude"]),
        step(Logs, "Read simulator logs", "Read the newest log lines of a simulator, or of one app on it").looks(Outside).takes(&["udid", "platform", "appId", "query", "limit"], &[]),
        step(Push, "Send push to simulator", "Show a notification on a simulator as if it came from the app's server").takes(&["udid", "platform", "appId", "title", "body"], &["appId", "title", "body"]),
        step(Shutdown, "Shut simulator down", "Shut a simulator down").repeats().takes(&["udid", "platform"], &["udid"]),
    ]
};

fn one_of(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

fn said(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

pub(super) fn field(step: DeviceStep, field: &str) -> Option<Value> {
    use DeviceStep as D;
    Some(match (step, field) {
        (_, "udid") => said("From device_list. Left out, the one that is running"),
        (_, "platform") => one_of(&["ios", "android"]),
        (_, "appId") => said("The app's bundle ID or package, such as com.example.app"),
        (D::Install, "path") => said("The built app, inside this chat's folder"),
        (D::Launch, "argv") => json!({
            "type": "array", "items": { "type": "string" }, "description": "What the app is started with. iOS only",
        }),
        (D::Press, "button") => one_of(&["home", "lock", "side", "siri", "back", "recents", "volume_up", "volume_down", "enter", "delete"]),
        (D::Gesture, "points") => json!({
            "type": "array", "minItems": 2, "maxItems": 60,
            "description": "Where the finger goes, in the order it goes there",
            "items": {
                "type": "object",
                "properties": { "x": { "type": "number" }, "y": { "type": "number" } },
                "required": ["x", "y"],
                "additionalProperties": false,
            },
        }),
        (D::Permit, "op") => one_of(&["grant", "revoke", "reset"]),
        (D::Permit, "service") => said("iOS: photos, camera, microphone, location, contacts, calendar and so on. Android: a permission such as android.permission.CAMERA"),
        (D::Appearance, "colorScheme") => one_of(&["light", "dark"]),
        (D::Location, "latitude" | "longitude") => json!({ "type": "number" }),
        _ => return None,
    })
}
