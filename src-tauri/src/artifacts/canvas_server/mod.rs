//! The canvas editor's server calls (opencanvas's `oc-server` routes), answered on this computer
//! over the document's own state: each command takes the live document as a Yjs v1 update, works
//! on a copy and hands back what changed as another update for the editor to apply.

pub(crate) mod doc;
pub(crate) mod history;
pub(crate) mod import;
pub(crate) mod links;
