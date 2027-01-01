use super::*;

pub(super) fn mouse(kind: &str, x: f64, y: f64, button: &str, buttons: u8, clicks: u64) -> Value {
    json!({
        "type": kind,
        "x": x,
        "y": y,
        "button": button,
        "buttons": buttons,
        "clickCount": clicks,
    })
}

pub(super) struct Key {
    pub(super) key: &'static str,
    pub(super) code: &'static str,
    pub(super) virtual_key: u32,
    pub(super) text: Option<&'static str>,
}

/// The keys an agent can press. Letters aren't among them: outside a field they are shortcuts, and no one
/// could say what one does.
pub(super) fn key(name: &str) -> Option<Key> {
    let (key, virtual_key, text) = match name {
        "Enter" => ("Enter", 13, Some("\r")),
        "Space" => (" ", 32, Some(" ")),
        "Escape" => ("Escape", 27, None),
        "Tab" => ("Tab", 9, None),
        "Backspace" => ("Backspace", 8, None),
        "Delete" => ("Delete", 46, None),
        "ArrowLeft" => ("ArrowLeft", 37, None),
        "ArrowUp" => ("ArrowUp", 38, None),
        "ArrowRight" => ("ArrowRight", 39, None),
        "ArrowDown" => ("ArrowDown", 40, None),
        "Home" => ("Home", 36, None),
        "End" => ("End", 35, None),
        "PageUp" => ("PageUp", 33, None),
        "PageDown" => ("PageDown", 34, None),
        _ => return None,
    };
    Some(Key {
        key,
        code: if name == "Space" { "Space" } else { key },
        virtual_key,
        text,
    })
}
