// Zoom presets from T3 packages/contracts/src/preview.ts (T3 Tools Inc., see NOTICE).
// Desktop page presentation. Only a person window can ask to alter the
// appearance of one of its own tabs, never a page currently driven by a task.
use crate::browser::*;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Appearance {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Presentation {
    zoom: u16,
    appearance: Appearance,
    viewport: Option<[u16; 2]>,
}

#[cfg(test)]
mod tests {
    

}
