//! What Misty reads from outside, in one place: a web page's readable text for an agent
//! (`read_page`) and a document's sections for an agent (`read_document`). They run in the
//! `misty-agents` worker, never in Misty.

#[cfg(debug_assertions)]
pub mod probe;

pub use documents_worker::{
    process as read_document, Operation as DocumentOperation, Request as DocumentRequest,
    Response as DocumentResponse, PROTOCOL_VERSION as DOCUMENT_PROTOCOL,
};

pub fn read_page(input: &[u8]) -> Vec<u8> {
    page_text::protocol::answer(input)
}

pub fn read_document_json(request: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    let request: DocumentRequest = serde_json::from_slice(request).ok()?;
    serde_json::to_vec(&read_document(request, bytes)).ok()
}
