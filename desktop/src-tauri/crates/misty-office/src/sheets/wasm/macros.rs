use super::*;
use crate::sheets::model::{Macro, MacroLibrary};

#[wasm_bindgen]
pub fn session_macros() -> String {
    with_session(|s| {
        let lib = &s.workbook().macros;
        serde_json::json!({
            "macros": lib.macros.iter().map(|m| serde_json::json!({
                "guid": m.guid, "name": m.name, "source": m.source, "autostart": m.autostart,
            })).collect::<Vec<_>>(),
            "customFunctions": lib.custom_functions.iter().map(|f| serde_json::json!({
                "guid": f.guid, "name": f.name, "source": f.source,
            })).collect::<Vec<_>>(),
        })
        .to_string()
    })
    .unwrap_or_else(|| r#"{"macros":[],"customFunctions":[]}"#.to_owned())
}

#[wasm_bindgen]
pub fn session_has_autostart_macros() -> bool {
    with_session(|s| s.workbook().macros.has_autostart()).unwrap_or(false)
}

fn edit_library(
    change: impl FnOnce(&mut MacroLibrary) -> Result<(), JsError>,
) -> Result<(), JsError> {
    with_session_mut(|session| {
        let mut next = session.workbook().macros.clone();
        change(&mut next)?;
        if next == session.workbook().macros {
            return Ok(());
        }
        next.check().map_err(js)?;
        session.edit(EditOperation::SetMacros(next)).map_err(js)
    })
}

fn find<'a>(lib: &'a mut MacroLibrary, guid: &str) -> Result<&'a mut Macro, JsError> {
    lib.macros
        .iter_mut()
        .find(|m| m.guid == guid)
        .ok_or_else(|| JsError::new("no macro with that id"))
}

#[wasm_bindgen]
pub fn session_set_macro(
    guid: &str,
    name: &str,
    source: &str,
    autostart: bool,
) -> Result<(), JsError> {
    edit_library(|lib| {
        let entry = Macro {
            guid: guid.to_owned(),
            name: name.trim().to_owned(),
            source: source.to_owned(),
            autostart,
        };
        match lib.macros.iter_mut().find(|m| m.guid == guid) {
            Some(existing) => *existing = entry,
            None => lib.macros.push(entry),
        }
        Ok(())
    })
}

fn find_any<'a>(
    lib: &'a mut MacroLibrary,
    guid: &str,
) -> Result<(&'a mut String, &'a mut String), JsError> {
    if let Some(m) = lib.macros.iter_mut().find(|m| m.guid == guid) {
        return Ok((&mut m.name, &mut m.source));
    }
    lib.custom_functions
        .iter_mut()
        .find(|f| f.guid == guid)
        .map(|f| (&mut f.name, &mut f.source))
        .ok_or_else(|| JsError::new("no macro with that id"))
}

#[wasm_bindgen]
pub fn session_set_macro_source(guid: &str, source: &str) -> Result<(), JsError> {
    edit_library(|lib| {
        *find_any(lib, guid)?.1 = source.to_owned();
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_rename_macro(guid: &str, name: &str) -> Result<(), JsError> {
    edit_library(|lib| {
        *find_any(lib, guid)?.0 = name.trim().to_owned();
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_set_custom_function_source(
    guid: &str,
    name: &str,
    source: &str,
) -> Result<(), JsError> {
    edit_library(|lib| {
        let entry = crate::sheets::model::CustomFunctionSource {
            guid: guid.to_owned(),
            name: name.trim().to_owned(),
            source: source.to_owned(),
        };
        match lib.custom_functions.iter_mut().find(|f| f.guid == guid) {
            Some(existing) => *existing = entry,
            None => lib.custom_functions.push(entry),
        }
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_set_macro_autostart(guid: &str, on: bool) -> Result<(), JsError> {
    edit_library(|lib| {
        find(lib, guid)?.autostart = on;
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_delete_macro(guid: &str) -> Result<(), JsError> {
    edit_library(|lib| {
        let before = lib.macros.len() + lib.custom_functions.len();
        lib.macros.retain(|m| m.guid != guid);
        lib.custom_functions.retain(|f| f.guid != guid);
        if lib.macros.len() + lib.custom_functions.len() == before {
            return Err(JsError::new("no macro with that id"));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() {
        session_new();
    }

    fn names() -> Vec<String> {
        with_session(|s| {
            s.workbook()
                .macros
                .macros
                .iter()
                .map(|m| m.name.clone())
                .collect()
        })
        .unwrap()
    }

    #[test]
    fn a_change_that_changes_nothing_leaves_no_undo_step() {
        fresh();
        session_set_macro("g1", "Fill", "x", false).unwrap();
        let before = with_session(|s| s.can_undo()).unwrap();
        assert!(before);
        session_set_macro_source("g1", "x").unwrap();
        with_session_mut(|s| s.undo().map(|_| ()).map_err(js)).unwrap();
        assert!(
            names().is_empty(),
            "the no-op was not a step, so one undo removed the macro"
        );
    }

    #[test]
    fn a_read_only_session_refuses_macro_edits() {
        fresh();
        session_set_read_only(true);
        let mut lib = MacroLibrary::default();
        lib.macros.push(Macro {
            guid: "g1".into(),
            name: "Fill".into(),
            source: "x".into(),
            autostart: false,
        });
        let refused = SESSION.with(|c| {
            c.borrow_mut()
                .as_mut()
                .unwrap()
                .edit(EditOperation::SetMacros(lib))
                .is_err()
        });
        assert!(refused);
        session_set_read_only(false);
        assert!(names().is_empty());
    }
}
