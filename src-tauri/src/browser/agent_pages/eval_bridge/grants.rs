use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunRequest {
    run_id: String,
}

pub(super) async fn run_follow(
    AxumState(bridge): AxumState<Bridge>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let body = match request::<RunRequest>(&bridge, &headers, &body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let follow = crate::agents::run_control::local_runs::read_follow(&body.run_id);
    reply(serde_json::to_value(follow).map_err(|error| error.to_string()))
}

pub(super) async fn run_cancel(
    AxumState(bridge): AxumState<Bridge>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let body = match request::<RunRequest>(&bridge, &headers, &body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    crate::agents::run_control::local_runs::cancel_run(&body.run_id);
    reply(Ok(json!({ "ok": true })))
}
