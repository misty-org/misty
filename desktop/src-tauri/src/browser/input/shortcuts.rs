use serde::{Deserialize, Serialize};
use tauri::State;

use crate::browser::BrowserSessionState;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserShortcutBinding {
    pub shortcut: String,
    pub allow_in_editable: bool,
}

pub(crate) fn current_shortcut_bindings(
    state: &BrowserSessionState,
) -> Vec<BrowserShortcutBinding> {
    state
        .shortcut_bindings
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub fn browser_shortcuts_update(
    state: State<'_, BrowserSessionState>,
    bindings: Vec<BrowserShortcutBinding>,
) -> Result<(), String> {
    if bindings.len() > 512 || bindings.iter().any(|binding| binding.shortcut.len() > 80) {
        return Err("Shortcut forwarding payload is invalid.".to_owned());
    }
    *state
        .shortcut_bindings
        .lock()
        .map_err(|_| "Browser shortcut state is unavailable.")? = bindings;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bindings_in_force_are_read_back() {
        let state = BrowserSessionState::default();
        assert!(current_shortcut_bindings(&state).is_empty());
        *state.shortcut_bindings.lock().unwrap() = vec![BrowserShortcutBinding {
            shortcut: "mod+k".to_owned(),
            allow_in_editable: true,
        }];
        let bindings = current_shortcut_bindings(&state);
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].shortcut, "mod+k");
        assert!(bindings[0].allow_in_editable);
    }
}
