use super::*;
use crate::fonts::cjk::{Region, Variant, set_default_region};

#[wasm_bindgen]
#[must_use]
pub fn set_cjk_default_region(code: &str) -> bool {
    Region::parse(code).map(set_default_region).is_some()
}

#[wasm_bindgen]
pub fn register_font_slice(variant: &str, bytes: &[u8]) -> Result<u32, JsError> {
    let variant =
        Variant::from_key(variant).ok_or_else(|| JsError::new("unknown CJK font variant"))?;
    let chars = crate::fonts::cjk::register_slice(variant, bytes)
        .map_err(|e| JsError::new(&e.to_string()))?;
    Ok(u32::try_from(chars).unwrap_or(u32::MAX))
}

#[wasm_bindgen]
#[must_use]
pub fn slide_font_needs() -> String {
    let wanted = with_viewer(|v| Ok(v.cjk_wanted.clone())).unwrap_or_default();
    font_needs_json(&wanted)
}

pub(crate) fn font_needs_json(wanted: &std::collections::BTreeSet<(Variant, char)>) -> String {
    let mut by_variant: BTreeMap<Variant, String> = BTreeMap::new();
    for &(variant, ch) in wanted {
        by_variant.entry(variant).or_default().push(ch);
    }
    let items: Vec<String> = by_variant
        .iter()
        .map(|(variant, chars)| {
            let chain: Vec<String> = variant
                .chain()
                .iter()
                .map(|v| format!("\"{}\"", v.key()))
                .collect();
            format!(
                "{{\"chain\":[{}],\"chars\":{}}}",
                chain.join(","),
                format::json_string(chars)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}
