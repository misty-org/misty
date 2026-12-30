//! The tools a run gets, and the rules about them.

pub(in crate::host) mod mcp_call;
pub(in crate::host) mod mcp_proxy;
#[cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "tests build their fixtures in their own temporary folders"
    )
)]
pub mod mcp_server;
pub(crate) mod permission_docs;
