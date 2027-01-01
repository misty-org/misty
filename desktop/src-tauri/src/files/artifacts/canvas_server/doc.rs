use yrs::updates::decoder::Decode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};

/// A document built from a Yjs v1 update (the editor's `Y.encodeStateAsUpdate`).
pub(crate) fn from_state(state: &[u8]) -> Result<Doc, String> {
    let doc = misty_office::notes::model::new_doc();
    if !state.is_empty() {
        let update = Update::decode_v1(state)
            .map_err(|err| format!("The canvas couldn't be read: {err}"))?;
        doc.transact_mut()
            .apply_update(update)
            .map_err(|err| format!("The canvas couldn't be read: {err}"))?;
    }
    Ok(doc)
}

/// Everything `doc` holds that a document at `before` lacks, as a Yjs v1 update.
pub(crate) fn changes_since(doc: &Doc, before: &StateVector) -> Vec<u8> {
    doc.transact().encode_state_as_update_v1(before)
}
