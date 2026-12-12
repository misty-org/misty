use super::*;
use capabilities::ready;
use serde_json::json;
use std::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};

const VIEW: &str = "misty-browser-1";

struct NoHost;

impl Host for NoHost {}

struct Powerful;

impl Capability for Powerful {
    fn name(&self) -> &'static str {
        "powerful"
    }

    fn call(&self, call: Call) -> Reply {
        ready(Ok(json!({ "origin": call.caller.origin })))
    }
}

fn web_api() -> WebAPI {
    WebAPI::new("misty-browser-", NoHost).with(Powerful)
}

fn run<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("capability suspended"),
    }
}

fn dispatch(
    web_api: &WebAPI,
    view: &str,
    url: &str,
    request: serde_json::Value,
) -> Result<Value, WebAPIError> {
    let request: Request = serde_json::from_value(request).unwrap();
    run(web_api.dispatch(view, &Url::parse(url).unwrap(), request))
}

#[test]
fn unknown_capabilities_are_not_supported() {
    let reply = dispatch(
        &web_api(),
        VIEW,
        "https://a.example/",
        json!({ "v": 1, "cap": "bluetooth", "method": "request-device" }),
    );
    assert_eq!(reply.unwrap_err().name, "NotSupportedError");
}

#[test]
fn only_prefixed_views_are_served() {
    let web_api = web_api();
    for view in ["main", "misty-agent-1", "misty-browse"] {
        let reply = dispatch(
            &web_api,
            view,
            "https://a.example/",
            json!({ "v": 1, "cap": "powerful", "method": "use" }),
        );
        assert_eq!(reply.unwrap_err().name, "SecurityError", "{view}");
    }
}

#[test]
fn powerful_capabilities_need_a_secure_context() {
    let web_api = web_api();
    let call = json!({ "v": 1, "cap": "powerful", "method": "use" });
    assert_eq!(
        dispatch(&web_api, VIEW, "http://plain.example/", call.clone())
            .unwrap_err()
            .name,
        "SecurityError"
    );
    assert_eq!(
        dispatch(&web_api, VIEW, "https://secure.example/page", call),
        Ok(json!({ "origin": "https://secure.example" }))
    );
}

#[test]
fn page_script_installs_the_transport() {
    let script = page_script();
    assert!(!script.contains("__WEB_API_CAPABILITIES__"));
    assert!(script.contains("plugin:web-api|call"));
    assert!(!script.contains("location.href"));
}
