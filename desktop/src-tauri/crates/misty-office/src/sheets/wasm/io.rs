use super::*;

#[wasm_bindgen]
pub fn session_doc_properties() -> String {
    with_session(|s| {
        let p = &s.workbook().properties;
        format!(
            "{{\"title\":{},\"subject\":{},\"description\":{},\"keywords\":{},\
\"creator\":{},\"lastModifiedBy\":{},\"created\":{},\"modified\":{},\"language\":{}}}",
            json_string(&p.title),
            json_string(&p.subject),
            json_string(&p.description),
            json_string(&p.keywords.join(", ")),
            json_string(&p.creator),
            json_string(&p.last_modified_by),
            json_string(&p.created),
            json_string(&p.modified),
            json_string(&p.language),
        )
    })
    .unwrap_or_else(|| "{}".to_owned())
}

#[wasm_bindgen]
pub fn session_set_doc_properties(
    title: &str,
    subject: &str,
    description: &str,
    keywords: &str,
    creator: &str,
) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let p = &mut session.workbook_mut().properties;
        p.title = title.trim().to_owned();
        p.subject = subject.trim().to_owned();
        p.description = description.trim().to_owned();
        p.keywords = keywords
            .split(',')
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
            .collect();
        p.creator = creator.trim().to_owned();
        Ok(())
    })
}

pub(crate) fn admit(bytes: &[u8]) -> Result<crate::sheets::import::Import, JsError> {
    let cancel = budget_token();
    crate::sheets::import::import_package_cancellable(bytes.to_vec(), Default::default(), &cancel)
        .map_err(js)
}

#[wasm_bindgen]
pub fn session_new() {
    set_session(WorkbookSession::with_sheet());
}

#[wasm_bindgen]
pub fn session_open_as(ext: &str, bytes: &[u8]) -> Result<(), JsError> {
    let format = crate::sheets::sdk::SessionFormat::for_extension(ext)
        .ok_or_else(|| JsError::new(&format!(".{ext} is not a format this build can open")))?;
    let cancel = budget_token();
    let session = WorkbookSession::open_as_cancellable(
        bytes.to_vec(),
        format,
        crate::sheets::sdk::SessionConfig::new(),
        &cancel,
    )
    .map_err(js)?;
    set_session(session);
    Ok(())
}

#[wasm_bindgen]
pub fn format_for_extension(ext: &str) -> String {
    crate::sheets::sdk::SessionFormat::for_extension(ext)
        .map(|f| f.extension().to_owned())
        .unwrap_or_default()
}

#[wasm_bindgen]
pub fn format_content_type(ext: &str) -> String {
    crate::sheets::sdk::SessionFormat::for_extension(ext)
        .map(|f| f.content_type().to_owned())
        .unwrap_or_default()
}

#[wasm_bindgen]
pub fn format_is_text(ext: &str) -> bool {
    matches!(
        crate::sheets::sdk::SessionFormat::for_extension(ext),
        Some(crate::sheets::sdk::SessionFormat::Delimited(_))
    )
}

#[wasm_bindgen]
pub fn openable_extensions() -> String {
    let offered: Vec<String> = CANDIDATE_EXTENSIONS
        .iter()
        .filter(|ext| crate::sheets::sdk::SessionFormat::for_extension(ext).is_some())
        .map(|ext| format!("\".{ext}\""))
        .collect();
    format!("[{}]", offered.join(","))
}

const CANDIDATE_EXTENSIONS: [&str; 7] = ["xlsx", "xlsm", "ods", "csv", "tsv", "tab", "psv"];

#[wasm_bindgen]
pub fn writable_extensions() -> String {
    let offered: Vec<String> = CANDIDATE_EXTENSIONS
        .iter()
        .filter(|ext| writable_format(ext).is_some())
        .map(|ext| format!("\".{ext}\""))
        .collect();
    format!("[{}]", offered.join(","))
}

fn writable_format(ext: &str) -> Option<crate::sheets::sdk::SessionFormat> {
    crate::sheets::sdk::SessionFormat::for_extension(ext)
        .filter(|format| format.extension().eq_ignore_ascii_case(ext))
}

#[wasm_bindgen]
pub fn session_format() -> String {
    with_session(|s| s.format().extension().to_owned()).unwrap_or_else(|| "xlsx".to_owned())
}

#[wasm_bindgen]
pub fn session_format_content_type() -> String {
    with_session(|s| s.format().content_type().to_owned()).unwrap_or_else(|| {
        crate::sheets::sdk::SessionFormat::Xlsx
            .content_type()
            .to_owned()
    })
}

#[wasm_bindgen]
pub fn session_save_loss() -> String {
    with_session(|s| describe_loss(&s.format_loss())).unwrap_or_default()
}

#[wasm_bindgen]
pub fn session_save_loss_for(ext: &str) -> String {
    let Some(format) = crate::sheets::sdk::SessionFormat::for_extension(ext) else {
        return String::new();
    };
    with_session(|s| describe_loss(&s.loss_writing(format))).unwrap_or_default()
}

#[wasm_bindgen]
pub fn session_export_pdf(sheet_index: usize) -> Result<Vec<u8>, JsError> {
    SESSION.with(|cell| {
        let guard = cell.borrow();
        let session = guard.as_ref().ok_or_else(|| JsError::new("no session"))?;
        session.export_pdf(sheet_index).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_export_pdf_loss(sheet_index: usize) -> String {
    with_session(|s| {
        s.export_pdf_with_report(sheet_index)
            .map(|(_, report)| describe_loss(&report))
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

fn describe_loss(loss: &crate::sheets::sdk::CompatibilityReport) -> String {
    if loss.is_empty() {
        return String::new();
    }
    let mut dropped: Vec<String> = Vec::new();
    let mut degraded: Vec<String> = Vec::new();
    let mut notes: Vec<&str> = Vec::new();
    for e in loss.entries() {
        if e.feature == crate::sheets::sdk::SIGNATURE_REMOVED {
            notes.push(crate::sheets::sdk::SIGNATURE_REMOVED_MESSAGE);
            continue;
        }
        match e.model {
            crate::sheets::sdk::ModelOutcome::Omitted => dropped.push(e.feature),
            crate::sheets::sdk::ModelOutcome::Degraded => degraded.push(e.feature),
            crate::sheets::sdk::ModelOutcome::Mapped => {}
        }
    }
    let mut parts = Vec::new();
    if !dropped.is_empty() {
        parts.push(format!("not written: {}", dropped.join(", ")));
    }
    if !degraded.is_empty() {
        parts.push(format!("written as values: {}", degraded.join(", ")));
    }
    let mut sentence = parts.join("; ");
    for note in notes {
        if !sentence.is_empty() {
            sentence.push_str(". ");
        }
        sentence.push_str(note);
    }
    sentence
}

#[wasm_bindgen]
pub fn session_save_delimited(sheet: usize, delimiter: u8) -> String {
    with_session(|s| crate::sheets::io::write_delimited(s.workbook(), sheet, delimiter))
        .unwrap_or_default()
}

#[wasm_bindgen]
pub fn session_set_personal_filter(sheet: usize, rows: &str) -> Result<(), JsError> {
    let rows: std::collections::BTreeSet<u32> =
        serde_json::from_str(rows).map_err(|why| JsError::new(&why.to_string()))?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        session.set_personal_filter(sheet, rows);
        Ok(())
    })
}

pub(crate) fn builtin_cell_styles() -> Vec<(&'static str, u32, Style)> {
    let tinted = |fill: &str, font: &str| Style {
        fill_color: Some(fill.to_owned()),
        font_color: Some(font.to_owned()),
        ..Default::default()
    };
    let heading = |size_hp: u32| Style {
        bold: true,
        font_size_hp: Some(size_hp),
        font_color: Some("1F4E79".to_owned()),
        ..Default::default()
    };
    vec![
        ("Normal", 0, Style::default()),
        ("Good", 26, tinted("C6EFCE", "006100")),
        ("Bad", 27, tinted("FFC7CE", "9C0006")),
        ("Neutral", 28, tinted("FFEB9C", "9C6500")),
        ("Title", 15, heading(36)),
        ("Heading 1", 16, heading(30)),
        ("Heading 2", 17, heading(26)),
        ("Heading 3", 18, heading(22)),
        ("Heading 4", 19, heading(22)),
        (
            "Total",
            25,
            Style {
                bold: true,
                ..Default::default()
            },
        ),
    ]
}

#[wasm_bindgen]
pub fn session_cell_styles() -> String {
    let mut out: Vec<(String, Option<u32>, Style)> = with_session(|s| {
        s.workbook()
            .cell_styles
            .iter()
            .map(|c| (c.name.clone(), c.builtin_id, c.style.clone()))
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    for (name, builtin, style) in builtin_cell_styles() {
        if !out.iter().any(|(n, _, _)| n.eq_ignore_ascii_case(name)) {
            out.push((name.to_owned(), Some(builtin), style));
        }
    }
    let items: Vec<String> = out
        .iter()
        .map(|(name, builtin, st)| {
            let mut parts = vec![format!("\"n\":{}", json_string(name))];
            if let Some(b) = builtin {
                parts.push(format!("\"b\":{b}"));
            }
            if st.bold {
                parts.push("\"bold\":1".to_owned());
            }
            if let Some(c) = &st.font_color {
                parts.push(format!("\"fg\":{}", json_string(c)));
            }
            if let Some(c) = &st.fill_color {
                parts.push(format!("\"bg\":{}", json_string(c)));
            }
            if let Some(hp) = st.font_size_hp {
                parts.push(format!("\"sz\":{}", hp as f64 / 2.0));
            }
            format!("{{{}}}", parts.join(","))
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[wasm_bindgen]
pub fn session_save_native() -> Result<Vec<u8>, JsError> {
    SESSION.with(|cell| {
        let guard = cell.borrow();
        let session = guard.as_ref().ok_or_else(|| JsError::new("no session"))?;
        session.save().map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_save_as(ext: &str) -> Result<Vec<u8>, JsError> {
    let format = writable_format(ext)
        .ok_or_else(|| JsError::new(&format!(".{ext} is not a format this build can write")))?;
    SESSION.with(|cell| {
        let guard = cell.borrow();
        let session = guard.as_ref().ok_or_else(|| JsError::new("no session"))?;
        session.save_as(format).map_err(js)
    })
}

#[cfg(test)]
mod save_as_tests {
    use super::{
        format_content_type, openable_extensions, session_save_as, session_save_loss,
        session_save_loss_for, writable_extensions,
    };
    use crate::sheets::wasm::{session_add_sheet, session_new, session_open_as, session_set_cell};

    #[test]
    fn writable_is_not_openable_under_another_name() {
        let openable = openable_extensions();
        let writable = writable_extensions();

        assert!(
            openable.contains("\".tab\""),
            "`.tab` opens, and this test's premise is that it does: {openable}"
        );
        assert!(
            !writable.contains("\".tab\""),
            "`.tab` names the TSV format, which does not write itself back under \
             that name: {writable}"
        );
        for ext in ["\".ods\"", "\".xlsx\"", "\".xlsm\"", "\".csv\"", "\".tsv\""] {
            assert!(
                writable.contains(ext),
                "{ext} is writable and absent: {writable}"
            );
        }
    }

    #[test]
    fn session_save_as_produces_ods_bytes_the_engine_reads_back() {
        session_new();
        session_set_cell(0, 0, 0, "Widget").unwrap();
        session_set_cell(0, 1, 0, "7").unwrap();

        let ods = session_save_as("ods").expect("`.ods` is a format this build writes");
        assert_eq!(
            crate::sheets::sdk::SessionFormat::for_bytes(&ods),
            Some(crate::sheets::sdk::SessionFormat::Ods),
            "the bytes have to be OpenDocument by their own content, not by the \
             name they were asked for"
        );
        assert_eq!(
            format_content_type("ods"),
            "application/vnd.oasis.opendocument.spreadsheet",
            "and the host has to know what to serve them as"
        );

        session_open_as("ods", &ods).expect("the bytes this engine wrote are ones it reads");
        assert_eq!(crate::sheets::wasm::session_cell_input(0, 0, 0), "Widget");
        assert_eq!(crate::sheets::wasm::session_cell_input(0, 1, 0), "7");
    }

    #[test]
    fn a_name_this_build_does_not_write_is_not_writable() {
        assert!(super::writable_format("numbers").is_none());
        assert!(
            super::writable_format("tab").is_none(),
            "`.tab` opens but is not a name this engine writes under"
        );
        assert!(super::writable_format("tsv").is_some(), "and `.tsv` is");
        session_new();
        assert!(session_save_as("tsv").is_ok());
        assert!(session_save_as("xlsm").is_ok());
    }

    #[test]
    fn session_save_loss_for_answers_about_the_chosen_format() {
        session_new();
        session_set_cell(0, 0, 0, "Widget").unwrap();
        crate::sheets::wasm::session_toggle_bold(0, 0, 0, 0, 0).unwrap();
        session_add_sheet().unwrap();

        assert_eq!(
            session_save_loss(),
            "",
            "the session's own format is `.xlsx`, which carries all of this"
        );
        assert_eq!(session_save_loss_for("xlsx"), "");
        let csv = session_save_loss_for("csv");
        assert!(
            csv.contains("other sheets"),
            "a second sheet is not written to a `.csv`, and that has to be said \
             before the file is on disk: {csv:?}"
        );
        let ods = session_save_loss_for("ods");
        assert!(
            ods.contains("cell formatting"),
            "the OpenDocument writer carries values, formulas and sheets, and no \
             formatting: {ods:?}"
        );
        assert!(
            !ods.contains("other sheets"),
            "and unlike a `.csv` it carries the second sheet, so it must not \
             claim otherwise: {ods:?}"
        );
    }

    #[test]
    fn a_removed_signature_is_told_as_a_sentence() {
        use crate::sheets::sdk::{CompatibilityReport, ModelOutcome, RetentionOutcome};
        let mut loss = CompatibilityReport::default();
        loss.record(
            crate::sheets::sdk::SIGNATURE_REMOVED,
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
        );
        assert_eq!(
            super::describe_loss(&loss),
            crate::sheets::sdk::SIGNATURE_REMOVED_MESSAGE
        );
        loss.record(
            "charts",
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
        );
        assert_eq!(
            super::describe_loss(&loss),
            format!(
                "not written: charts. {}",
                crate::sheets::sdk::SIGNATURE_REMOVED_MESSAGE
            )
        );
    }
}

#[cfg(test)]
mod untouched_save_tests {
    use super::{session_open_as, session_save_as};
    use crate::sheets::wasm::{session_new, session_set_cell};

    fn keeps_original() -> bool {
        crate::sheets::wasm::with_session(crate::sheets::sdk::WorkbookSession::is_unmodified)
            .unwrap_or(false)
    }

    #[test]
    fn an_unedited_workbook_keeps_its_original_under_the_host_clock() {
        session_new();
        session_set_cell(0, 0, 0, "=TODAY()").unwrap();
        session_set_cell(0, 1, 0, "kept").unwrap();
        let original = session_save_as("xlsx").unwrap();

        crate::sheets::wasm::calc::session_set_volatile(46_000.5, 7.0);
        session_open_as("xlsx", &original).unwrap();
        assert!(
            keeps_original(),
            "opening under the host clock gave up the original"
        );

        crate::sheets::wasm::calc::session_set_volatile(46_001.25, 8.0);
        assert!(keeps_original(), "setting the clock gave up the original");
        let _ = crate::sheets::wasm::calc::session_recalculate();
        assert!(keeps_original(), "a recalculation gave up the original");
        assert_eq!(
            session_save_as("xlsx").unwrap(),
            original,
            "an unedited workbook did not save back byte for byte"
        );
    }
}

#[cfg(test)]
mod undo_delete_names_tests {
    use crate::sheets::wasm::{
        session_define_name, session_delete_rows, session_names, session_new, session_undo,
    };

    fn refers(name: &str) -> String {
        let all: serde_json::Value = serde_json::from_str(&session_names()).unwrap();
        all.as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == name)
            .map(|n| {
                n["refersTo"]
                    .as_str()
                    .or(n["formula"].as_str())
                    .unwrap_or("")
                    .to_owned()
            })
            .unwrap_or_default()
    }

    #[test]
    fn undoing_a_row_delete_restores_the_names_it_broke() {
        session_new();
        session_define_name("Rate", "Sheet1!$A$10").unwrap();
        let before = refers("Rate");
        assert!(before.contains("$A$10"), "set up: {before}");
        session_delete_rows(0, 9, 1).unwrap();
        assert!(
            refers("Rate").contains("#REF!"),
            "the delete broke the name: {}",
            refers("Rate")
        );
        session_undo().unwrap();
        assert_eq!(refers("Rate"), before, "undo did not restore the name");
    }
}
