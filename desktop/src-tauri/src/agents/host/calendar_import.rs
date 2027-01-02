//! Read-only Calendar migration commands:
//! - `calendar_ics_fetch_url`: Fetches a read-only HTTPS `.ics` feed after blocking all
//!   non-HTTPS schemes and private/loopback/link-local/metadata IP addresses (SSRF protection).
//! - `calendar_apple_discover`: Optional read-only Apple Calendar event summary on macOS
//!   (never mutates Apple Calendar; returns empty + note when unavailable or non-macOS).

use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::project::person_window;

const MAX_ICS_BYTES: usize = 4 * 1024 * 1024; // 4 MiB

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleCalendarEvent {
    pub uid: String,
    pub calendar_name: String,
    pub title: String,
    pub start_iso: String,
    pub end_iso: String,
    pub all_day: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleCalendarDiscoverResponse {
    pub supported: bool,
    pub events: Vec<AppleCalendarEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

pub(crate) fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || (octets[0] == 100 && (64..=127).contains(&octets[1])) // CGNAT 100.64.0.0/10
                || octets[0] == 0
        }
        IpAddr::V6(v6) => {
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (seg0 & 0xffc0) == 0xfe80 // link-local fe80::/10
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| is_blocked_ip(IpAddr::V4(v4)))
        }
    }
}

/// Validates an external `.ics` feed URL: strictly HTTPS, no credentials in URL, no private hosts.
pub(crate) fn validate_ics_feed_url(raw: &str) -> Result<url::Url, String> {
    let trimmed = raw.trim();
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| "Enter a valid HTTPS calendar feed URL.".to_owned())?;
    if parsed.scheme() != "https" {
        return Err("Calendar feeds must use HTTPS.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Remove embedded credentials from the feed URL.".into());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Calendar feed URL is missing a hostname.".to_owned())?
        .to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".local") || host.ends_with(".internal") {
        return Err("Private or local network calendar URLs are blocked.".into());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_blocked_ip(ip) {
            return Err("Private or local network calendar URLs are blocked.".into());
        }
    }
    Ok(parsed)
}

fn check_resolved_host_public(parsed: &url::Url) -> Result<(), String> {
    let host = parsed
        .host_str()
        .ok_or_else(|| "Calendar feed URL is missing a hostname.".to_owned())?;
    let port = parsed.port_or_known_default().unwrap_or(443);
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|_| "Could not resolve calendar feed hostname.".to_owned())?;
    let mut saw_any = false;
    for addr in addrs {
        saw_any = true;
        if is_blocked_ip(addr.ip()) {
            return Err("Calendar feed resolved to a blocked private network address.".into());
        }
    }
    if !saw_any {
        return Err("Could not resolve calendar feed hostname.".into());
    }
    Ok(())
}

/// Fetches a read-only HTTPS `.ics` calendar feed with private-network blocking and size cap.
#[tauri::command]
pub async fn calendar_ics_fetch_url(
    webview: tauri::Webview,
    url: String,
) -> Result<String, String> {
    person_window(&webview)?;
    let parsed = validate_ics_feed_url(&url)?;
    let parsed_for_dns = parsed.clone();
    tokio::task::spawn_blocking(move || check_resolved_host_public(&parsed_for_dns))
        .await
        .map_err(|e| e.to_string())??;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("MistyCalendarImport/1.0")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(parsed)
        .send()
        .await
        .map_err(|e| format!("Could not reach calendar feed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Calendar feed returned HTTP {}.",
            resp.status().as_u16()
        ));
    }
    if let Some(len) = resp.content_length() {
        if len as usize > MAX_ICS_BYTES {
            return Err("Calendar feed exceeds the 4 MiB limit.".into());
        }
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Could not read calendar feed: {e}"))?;
    if bytes.len() > MAX_ICS_BYTES {
        return Err("Calendar feed exceeds the 4 MiB limit.".into());
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("URL did not return a valid iCalendar (.ics) feed.".into());
    }
    Ok(text)
}

/// Optional read-only Apple Calendar discovery on macOS (returns unsupported note on other OSes).
#[tauri::command]
pub async fn calendar_apple_discover(
    webview: tauri::Webview,
) -> Result<AppleCalendarDiscoverResponse, String> {
    person_window(&webview)?;
    #[cfg(not(target_os = "macos"))]
    {
        return Ok(AppleCalendarDiscoverResponse {
            supported: false,
            events: Vec::new(),
            note: Some(
                "Apple Calendar import is only available on macOS. Export an .ics file instead."
                    .into(),
            ),
        });
    }
    #[cfg(target_os = "macos")]
    {
        crate::files::blocking(|| {
            // Read-only JXA script querying Calendar.app for events in the next 90 days (never writes).
            let script = r#"
const app = Application('Calendar');
const now = new Date();
const from = new Date(now.getTime() - 14 * 86400000);
const to = new Date(now.getTime() + 90 * 86400000);
const out = [];
for (const cal of app.calendars()) {
  const calName = cal.name();
  let evs = [];
  try { evs = cal.events.whose({ _and: [{ startDate: { _greaterThan: from } }, { startDate: { _lessThan: to } }] })(); } catch (e) { continue; }
  for (const ev of evs.slice(0, 60)) {
    try {
      out.push({
        uid: String(ev.uid() || ''),
        calendarName: String(calName || ''),
        title: String(ev.summary() || ''),
        startIso: ev.startDate().toISOString(),
        endIso: ev.endDate().toISOString(),
        allDay: Boolean(ev.alldayEvent()),
        location: ev.location() ? String(ev.location()) : null,
        note: ev.description() ? String(ev.description()).slice(0, 2000) : null
      });
    } catch (e) {}
    if (out.length >= 200) break;
  }
  if (out.length >= 200) break;
}
JSON.stringify(out);
"#;
            let output = std::process::Command::new("osascript")
                .args(["-l", "JavaScript", "-e", script])
                .env("GIT_TERMINAL_PROMPT", "0")
                .output();
            match output {
                Ok(out) if out.status.success() => {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let parsed: Vec<AppleCalendarEvent> = serde_json::from_str(stdout.trim())
                        .unwrap_or_default();
                    Ok(AppleCalendarDiscoverResponse {
                        supported: true,
                        events: parsed,
                        note: None,
                    })
                }
                _ => Ok(AppleCalendarDiscoverResponse {
                    supported: true,
                    events: Vec::new(),
                    note: Some("Allow Misty to read Calendar in macOS Privacy settings, or export an .ics file from Apple Calendar.".into()),
                }),
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_ics_urls_and_blocks_private_networks() {
        assert!(
            validate_ics_feed_url("https://calendar.google.com/calendar/ical/test/basic.ics")
                .is_ok()
        );
        assert!(validate_ics_feed_url("http://calendar.google.com/basic.ics").is_err());
        assert!(validate_ics_feed_url("https://localhost/feed.ics").is_err());
        assert!(validate_ics_feed_url("https://127.0.0.1/feed.ics").is_err());
        assert!(validate_ics_feed_url("https://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_ics_feed_url("https://10.0.0.5/feed.ics").is_err());
        assert!(validate_ics_feed_url("https://user:pass@example.com/feed.ics").is_err());
        assert!(is_blocked_ip("192.168.1.1".parse().unwrap()));
        assert!(is_blocked_ip("100.64.0.1".parse().unwrap()));
        assert!(is_blocked_ip("::1".parse().unwrap()));
        assert!(is_blocked_ip("fc00::1".parse().unwrap()));
        assert!(!is_blocked_ip("142.250.190.46".parse().unwrap()));
    }
}
