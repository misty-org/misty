use super::super::tests::{item, populate, REPO};
use super::*;
fn change(field: &str, value: Value) -> Change {
    Change {
        item_id: "entry1".into(),
        item_revision: digest(&item()),
        field_id: field.into(),
        value,
    }
}
#[test]
fn sends_only_one_reviewed_field_as_graphql_variables() {
    let page = populate();
    for (field, value, clause) in [
        ("F_1", json!("opt2"), "singleSelectOptionId"),
        ("F_2", json!("private } SELECT"), "text:"),
        ("F_3", json!("3.5"), "number:"),
        ("F_4", json!("2028-02-29"), "date:"),
        ("F_5", json!("iter"), "iterationId"),
        ("F_1", Value::Null, "clearProjectV2ItemFieldValue"),
    ] {
        let (query, vars) = change(field, value).prepare("project", &page).unwrap();
        assert!(query.contains(clause));
        assert!(!query.contains("private"));
        assert_eq!(vars["itemId"], "entry1");
        assert_eq!(vars["fieldId"], field);
        if field == "F_3" {
            assert_eq!(vars["value"], 3.5)
        }
    }
}
#[test]
fn rejects_stale_partial_unsupported_and_unconfirmed_changes() {
    let mut page = populate();
    for (field, input) in [
        ("F_title", "Rename"),
        ("F_1", "missing"),
        ("F_1", "opt1"),
        ("F_2", " "),
        ("F_3", "NaN"),
        ("F_4", "2026-02-29"),
        ("F_5", "other"),
    ] {
        assert!(change(field, json!(input))
            .prepare("project", &page)
            .is_err());
    }
    let save = change("F_1", json!("opt2"));
    page.rows[0].limited = true;
    assert!(save.prepare("project", &page).is_err());
    page.rows[0].limited = false;
    page.rows[0].revision = "other".into();
    assert!(save.prepare("project", &page).is_err());
    let mut data = json!({"change":{"projectV2Item":item()}});
    assert!(save.confirm(REPO, &mut populate(), &data).is_err());
    data["change"]["projectV2Item"]["fieldValues"]["nodes"][0]["optionId"] = json!("opt2");
    save.confirm(REPO, &mut populate(), &data).unwrap();
    data["change"]["projectV2Item"]["fieldValues"]["nodes"] = json!([]);
    change("F_1", Value::Null)
        .confirm(REPO, &mut populate(), &data)
        .unwrap();
}
