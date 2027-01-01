use super::*;

#[test]
fn a_real_phone_is_never_a_target() {
    for id in [
        "R58M123ABC",
        "192.168.1.4:5555",
        "emulator-",
        "--help",
        "emulator-99999",
    ] {
        assert!(target(&json!({ "udid": id })).is_err(), "{id}");
    }
    assert_eq!(
        target(&json!({ "udid": "emulator-5554" })),
        Ok(Target::Android("emulator-5554".to_owned()))
    );
}

#[test]
fn running_simulators_are_found_in_both_lists() {
    let ios =
        r#"{"devices":{"iOS 26":[{"udid":"A","state":"Booted"},{"udid":"B","state":"Shutdown"}]}}"#;
    assert_eq!(booted(ios), ["A"]);
    let android =
        "List of devices attached\nemulator-5554\tdevice\nemulator-5556\toffline\nR58M\tdevice\n";
    assert_eq!(emulators(android), ["emulator-5554"]);
}

#[test]
fn an_app_id_holds_nothing_a_shell_reads() {
    assert!(app_id(&json!({ "appId": "com.example.app" })).is_ok());
    for id in ["", "-rf", "a;reboot", "a b", "$(id)"] {
        assert!(app_id(&json!({ "appId": id })).is_err(), "{id}");
    }
}

#[test]
fn an_android_screen_is_read_as_things_to_tap() {
    let screen = r#"<hierarchy><node text="Sign &amp; go" resource-id="a:id/go" class="android.widget.Button" content-desc="" clickable="true" enabled="true" password="false" bounds="[0,100][200,300]"><node text="" class="android.view.View" content-desc="" clickable="false" enabled="true" bounds="[0,0][10,10]" /></node><node text="hunter2" class="android.widget.EditText" clickable="true" enabled="true" password="true" bounds="[0,0][10,10]" /></hierarchy>"#;
    let found = android_elements(screen);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0]["label"], "Sign & go");
    assert_eq!(
        (found[0]["x"].as_i64(), found[0]["y"].as_i64()),
        (Some(100), Some(200))
    );
    assert_eq!(found[1]["label"], "password field");
}

#[test]
fn ios_apps_are_read_from_apples_list() {
    let list = "{\n    \"com.example.app\" =     {\n        ApplicationType = User;\n        CFBundleDisplayName = \"My App\";\n        CFBundleIdentifier = \"com.example.app\";\n    };\n}";
    assert_eq!(
        ios_apps(list),
        [json!({ "appId": "com.example.app", "name": "My App", "type": "User" })]
    );
}

#[test]
fn the_newest_lines_come_last() {
    assert_eq!(
        newest("a one\nb\na two\na three", "A ", 2),
        ["a two", "a three"]
    );
}
