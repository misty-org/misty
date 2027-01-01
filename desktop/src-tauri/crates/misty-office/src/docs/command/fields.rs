// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{CommonField, Operation, Pos};

pub fn common_field(kind: &str, result: String) -> Result<CommonField, String> {
    match kind.to_ascii_lowercase().as_str() {
        "page" => Ok(CommonField::Page),
        "numpages" => Ok(CommonField::NumPages),
        "date" => Ok(CommonField::Date {
            format: None,
            result,
        }),
        "time" => Ok(CommonField::Time {
            format: None,
            result,
        }),
        "filename" => Ok(CommonField::FileName { result }),
        "author" => Ok(CommonField::Author { result }),
        other => Err(format!("unknown field kind: {other}")),
    }
}

pub fn insert_field(
    at: Pos,
    kind: &str,
    result: String,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    let common = common_field(kind, result)?;
    let field_id = ids().ok_or_else(|| "id space exhausted".to_owned())?;
    let result_id = ids().ok_or_else(|| "id space exhausted".to_owned())?;
    Ok(vec![Operation::InsertField {
        at,
        field: Box::new(common.build(field_id, result_id)),
    }])
}
