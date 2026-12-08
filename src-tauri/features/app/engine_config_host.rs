use std::time::Duration;

use engine_config::host::{AppServerError, Host, Pending};
use serde_json::Value;

pub(crate) fn install() {
    engine_config::host::set(Host {
        version: env!("CARGO_PKG_VERSION"),
        is_person_window: crate::browser::app_windows::is_person_window,
        find_program: crate::engines::resolve::find_program,
        search_path: crate::engines::resolve::search_path,
        command_for: crate::engines::resolve::command_for,
        engine_bin: crate::engines::engine_bin,
        installed: crate::engines::installed,
        engine_busy: crate::engines::runs::engine_busy,
        codex_home: crate::engines::codex_home,
        codex_app_server_call,
    });
}

fn codex_app_server_call(
    command: tokio::process::Command,
    method: &'static str,
    limit: Duration,
) -> Pending<Result<Value, AppServerError>> {
    use crate::engines::codex_rpc::{RpcError, Session};
    let failure = |error: RpcError| match error {
        RpcError::NotInstalled => AppServerError::NotInstalled,
        RpcError::Refused { message, .. } => AppServerError::Refused { message },
        RpcError::Failed(reason) => AppServerError::Failed(reason),
    };
    Box::pin(async move {
        let mut session = Session::start(command, false, limit)
            .await
            .map_err(failure)?;
        let read = session.call(method, Value::Null).await;
        session.stop().await;
        read.map_err(failure)
    })
}
