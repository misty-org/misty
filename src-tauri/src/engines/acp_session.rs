// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/qoder_session.rs.













#[path = "acp_framing.rs"]
mod framing;
pub(crate) use framing::{
    encode_ndjson, jsonrpc_error_response, jsonrpc_id_key, jsonrpc_request,
};

pub(crate) const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
