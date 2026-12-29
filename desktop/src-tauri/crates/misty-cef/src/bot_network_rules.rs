//! GraphQL query-only verification, dangerous action URL detection, and
//! expired sign-in redirect detection for `bot_network_lock`.

use url::Url;

use crate::bot_network_lock::SiteAuthState;

/// Strictly verifies that a JSON HTTP body is a GraphQL query-only request
/// (zero mutations, zero subscriptions, valid UTF-8 JSON, fail-closed on ambiguity).
pub fn is_verified_query_only_graphql(body: &str) -> bool {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(body) else {
        return false;
    };
    match parsed {
        serde_json::Value::Object(obj) => verify_single_graphql_object(&obj),
        serde_json::Value::Array(items) if !items.is_empty() && items.len() <= 20 => items
            .iter()
            .all(|item| item.as_object().is_some_and(verify_single_graphql_object)),
        _ => false,
    }
}

fn verify_single_graphql_object(obj: &serde_json::Map<String, serde_json::Value>) -> bool {
    let Some(query) = obj.get("query").and_then(serde_json::Value::as_str) else {
        return false;
    };
    is_query_only_graphql_document(query)
}

fn is_query_only_graphql_document(doc: &str) -> bool {
    let stripped = strip_graphql_comments_and_strings(doc);
    let trimmed = stripped.trim();
    if trimmed.is_empty() || !trimmed.contains('{') {
        return false;
    }

    let mut depth = 0i32;
    let mut top_tokens = Vec::new();
    let mut current = String::new();
    let mut saw_operation = false;

    for ch in trimmed.chars() {
        if depth == 0 {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                current.push(ch);
            } else {
                if !current.is_empty() {
                    top_tokens.push(std::mem::take(&mut current));
                }
                if ch == '{' {
                    if let Some(first) = top_tokens.first().map(|s| s.as_str()) {
                        match first {
                            "query" => saw_operation = true,
                            "fragment" => {}
                            "mutation" | "subscription" => return false,
                            _ => return false,
                        }
                    } else {
                        saw_operation = true;
                    }
                    top_tokens.clear();
                    depth += 1;
                } else if ch == '}' {
                    return false;
                }
            }
        } else if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth < 0 {
                return false;
            }
        }
    }

    if depth != 0 || !current.is_empty() || !top_tokens.is_empty() {
        return false;
    }
    saw_operation
}

fn strip_graphql_comments_and_strings(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        if i + 2 < bytes.len() && &bytes[i..i + 3] == b"\"\"\"" {
            i += 3;
            while i + 2 < bytes.len() {
                if &bytes[i..i + 3] == b"\"\"\"" && bytes.get(i.wrapping_sub(1)) != Some(&b'\\') {
                    i += 3;
                    break;
                }
                i += 1;
            }
            out.push(' ');
            continue;
        }
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push(' ');
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Detects dangerous state-changing action tokens in URL paths or query parameters.
pub fn detect_dangerous_action_url(url: &Url) -> Option<&'static str> {
    const DANGEROUS_SEGMENTS: &[&str] = &[
        "logout",
        "log-out",
        "log_out",
        "signout",
        "sign-out",
        "sign_out",
        "unsubscribe",
        "optout",
        "opt-out",
        "delete",
        "destroy",
        "remove",
        "confirm",
        "checkout",
        "check-out",
        "pay",
        "payment",
        "purchase",
        "buy",
        "place_order",
        "place-order",
        "take_quiz",
        "take-quiz",
        "takequiz",
        "start_attempt",
        "start-attempt",
        "begin_attempt",
        "begin-attempt",
        "resume_attempt",
        "resume-attempt",
        "submit",
        "turn_in",
        "turn-in",
        "publish",
    ];

    if let Some(segments) = url.path_segments() {
        for seg in segments {
            let lower = seg.to_ascii_lowercase();
            for &token in DANGEROUS_SEGMENTS {
                if lower == token || lower.split(['.', '-', '_', ':']).any(|part| part == token) {
                    return Some(token);
                }
            }
        }
    }

    for (key, value) in url.query_pairs() {
        let k = key.to_ascii_lowercase();
        let v = value.to_ascii_lowercase();
        if k == "_method" && matches!(v.as_str(), "post" | "put" | "patch" | "delete") {
            return Some("_method");
        }
        for &token in DANGEROUS_SEGMENTS {
            if k == token || v == token {
                return Some(token);
            }
        }
    }

    None
}

/// Detects expired sign-in redirects or auth challenges on a `MySites` tab.
pub fn detect_auth_required(
    site: &str,
    original_url: &str,
    final_url: &str,
    http_status: Option<u16>,
    has_password_or_otp_input: bool,
) -> Option<SiteAuthState> {
    if http_status == Some(401) {
        return Some(SiteAuthState::AuthRequired {
            site: site.to_owned(),
            redirected_to: final_url.to_owned(),
            reason: "Site returned HTTP 401 Unauthorized; owner sign-in required.".to_owned(),
        });
    }
    if has_password_or_otp_input {
        return Some(SiteAuthState::AuthRequired {
            site: site.to_owned(),
            redirected_to: final_url.to_owned(),
            reason: "Page presents password or OTP challenge; owner sign-in required.".to_owned(),
        });
    }

    let Ok(parsed_final) = Url::parse(final_url) else {
        return None;
    };
    let final_host = parsed_final
        .host_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let final_path = parsed_final.path().to_ascii_lowercase();

    const SSO_HOSTS: &[&str] = &[
        "accounts.google.com",
        "login.microsoftonline.com",
        "login.live.com",
        "appleid.apple.com",
        "okta.com",
        "auth0.com",
        "onelogin.com",
        "duosecurity.com",
    ];
    let is_sso_host = SSO_HOSTS.iter().any(|h| domain_matches(&final_host, h));
    let is_login_path = [
        "/login",
        "/signin",
        "/sign-in",
        "/sign_in",
        "/auth",
        "/oauth",
        "/sso",
        "/saml",
        "/challenge",
        "/otp",
        "/mfa",
        "/2fa",
        "/verify",
    ]
    .iter()
    .any(|seg| final_path.contains(seg));

    let redirected = original_url.trim() != final_url.trim();
    if is_sso_host || (is_login_path && (redirected || final_path.ends_with("/login"))) {
        return Some(SiteAuthState::AuthRequired {
            site: site.to_owned(),
            redirected_to: final_url.to_owned(),
            reason: "Redirected to sign-in or authentication challenge; owner sign-in required."
                .to_owned(),
        });
    }
    None
}

pub(crate) fn canonical_link_key(url: &Url) -> String {
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let path = url.path();
    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    format!("{}://{host}{port}{path}{query}", url.scheme())
}

pub(crate) fn domain_matches(host: &str, domain: &str) -> bool {
    let d = domain.trim_end_matches('.').to_ascii_lowercase();
    host == d
        || host
            .strip_suffix(&d)
            .is_some_and(|prefix| prefix.ends_with('.'))
}
