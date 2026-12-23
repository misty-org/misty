use std::future::Future;

use super::{current, server, Captured, Token, TOKEN_TRANSPORT};

pub(crate) struct HostTokens {
    pub access: String,
    pub refresh: String,
}

#[derive(serde::Deserialize)]
struct Started {
    access_token: String,
    refresh_token: String,
}

fn endpoint(base: &url::Url) -> url::Url {
    let mut endpoint = base.clone();
    endpoint.set_path(&format!(
        "{}/me/sessions/host",
        base.path().trim_end_matches('/')
    ));
    endpoint.set_query(None);
    endpoint
}

pub(crate) fn host_session_url(api_base: &str) -> Result<url::Url, String> {
    Ok(endpoint(&server(api_base)?))
}

pub(crate) async fn start_host_session<F, P>(
    api_base: &str,
    proof_for: P,
) -> Result<HostTokens, String>
where
    P: Fn(Option<String>) -> F,
    F: Future<Output = Result<String, String>>,
{
    let url = server(api_base)?;
    let client = current(&url)?;
    let endpoint = endpoint(&url);
    let mut refreshed = false;
    for _ in 0..3 {
        let nonce = client.nonce.lock().ok().and_then(|nonce| nonce.clone());
        let proof = proof_for(nonce).await?;
        let used = client.access_header();
        let builder = client
            .http
            .post(endpoint.clone())
            .header(TOKEN_TRANSPORT.0, TOKEN_TRANSPORT.1)
            .header("X-Misty-CSRF", "1")
            .header("X-Misty-App-Version", env!("CARGO_PKG_VERSION"))
            .json(&serde_json::json!({ "proof": proof }));
        let response = client
            .authorize(builder, &reqwest::Method::POST, &endpoint, Token::Access)?
            .send()
            .await
            .map_err(|_| "Could not reach the Misty server".to_owned())?;
        let status = response.status().as_u16();
        if client.heard(status, response.headers()) {
            continue;
        }
        if let Captured::Ended = client.capture(&url, response.headers())? {
            return Err("Sign in again.".into());
        }
        if status == 401 && !refreshed {
            refreshed = true;
            let answer = client
                .rotate(super::refresh::refresh_endpoint(&url), used)
                .await?;
            if answer.ended || !(200..300).contains(&answer.status) {
                return Err("Sign in again.".into());
            }
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!(
                "The server didn't start the agents host's session ({status})."
            ));
        }
        let started: Started = response
            .json()
            .await
            .map_err(|_| "The server sent an answer Misty can't read.".to_owned())?;
        return Ok(HostTokens {
            access: started.access_token,
            refresh: started.refresh_token,
        });
    }
    Err("The server didn't start the agents host's session.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_session_is_asked_of_the_api_base() {
        assert_eq!(
            host_session_url("https://misty.example/api/")
                .unwrap()
                .as_str(),
            "https://misty.example/api/me/sessions/host"
        );
        assert_eq!(
            host_session_url("https://misty.example").unwrap().as_str(),
            "https://misty.example/me/sessions/host"
        );
    }
}
