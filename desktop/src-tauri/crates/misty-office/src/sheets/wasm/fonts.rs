use super::*;
use crate::sheets::render::cjk::{Region, Variant, region_for, set_default_region};

#[wasm_bindgen]
pub fn font_css_stack_for(name: &str, region: &str) -> String {
    let region = Region::parse(region).unwrap_or_else(crate::sheets::render::cjk::default_region);
    crate::sheets::layout::css_stack_for(name, region)
}

#[wasm_bindgen]
#[must_use]
pub fn cjk_region_for(family: &str, text: &str) -> String {
    let family = (!family.is_empty()).then_some(family);
    region_for(family, text).code().to_owned()
}

#[wasm_bindgen]
#[must_use]
pub fn set_cjk_default_region(code: &str) -> bool {
    Region::parse(code).map(set_default_region).is_some()
}

#[wasm_bindgen]
pub fn register_font_slice(variant: &str, bytes: &[u8]) -> Result<u32, JsError> {
    let variant =
        Variant::from_key(variant).ok_or_else(|| JsError::new("unknown CJK font variant"))?;
    let chars = crate::sheets::render::cjk::register_slice(variant, bytes).map_err(js)?;
    Ok(u32::try_from(chars).unwrap_or(u32::MAX))
}

#[wasm_bindgen]
#[must_use]
pub fn session_export_pdf_font_needs(sheet_index: usize) -> String {
    let needs =
        with_session(|s| s.pdf_font_needs(sheet_index).unwrap_or_default()).unwrap_or_default();
    let items: Vec<String> = needs
        .iter()
        .map(|(variant, chars)| {
            let chain: Vec<String> = variant
                .chain()
                .iter()
                .map(|v| json_string(&v.key()))
                .collect();
            format!(
                "{{\"chain\":[{}],\"chars\":{}}}",
                chain.join(","),
                json_string(chars)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}
