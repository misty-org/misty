//! A document's sections for an agent (`read_document`). Reading runs in the `misty-agents`
//! worker, never in Misty.

pub use crate::documents::worker::{
    process as read_document, Request as DocumentRequest, Response as DocumentResponse,
};

pub fn read_document_json(request: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    let request: DocumentRequest = serde_json::from_slice(request).ok()?;
    serde_json::to_vec(&read_document(request, bytes)).ok()
}
