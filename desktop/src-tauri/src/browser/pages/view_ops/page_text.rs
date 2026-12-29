// What the person's open web page says, for the agent they ask about it.
//
// Only the page on their own screen is read, never a private tab. A page that asks someone to sign in
// gives its address and nothing else.
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::bot_pages::{read, sign_in};
use crate::browser::*;

const UNAVAILABLE: &str = "This page can't be read.";
const MOST_TEXT: usize = 20_000;
const MOST_TITLE: usize = 300;
/// A message to an agent waits for this, so it is short.
const WAIT: std::time::Duration = std::time::Duration::from_secs(3);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageTextRequest {
    id: String,
    scope_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageText {
    url: String,
    title: String,
    text: String,
    truncated: bool,
    sign_in: bool,
}

/// A page the person opened themselves, in a profile that is kept.
fn readable(request: &PageTextRequest, profile: &str, session: Option<&BrowserSession>) -> bool {
    request.id.starts_with("page-")
        && super::find::eligible_page(&request.id, Some(&request.scope_id), profile, session)
        && session.is_some_and(|session| session.store_id.is_some())
}

fn permitted(app: &AppHandle, owner: &str, request: &PageTextRequest) -> bool {
    let Some(profile) = app_windows::profile_for_owner(owner) else {
        return false;
    };
    let state = app.state::<BrowserSessionState>();
    let Ok(sessions) = state.sessions.lock() else {
        return false;
    };
    readable(request, &profile, sessions.get(&request.id))
}

fn web(page: &AgentPage) -> Result<url::Url, String> {
    let mut url = page.url()?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(UNAVAILABLE.into());
    }
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Ok(url)
}

async fn read_page(page: &AgentPage) -> Result<PageText, String> {
    let url = web(page)?;
    let closed = |url: &url::Url| PageText {
        url: sign_in::clean(url).to_string(),
        title: String::new(),
        text: String::new(),
        truncated: false,
        sign_in: true,
    };
    if sign_in::asks(page, &url).await? {
        return Ok(closed(&url));
    }
    let found = read::text_of(page, "").await?;
    // The page may have gone somewhere else, or begun asking for a password, while it was read.
    let now = web(page)?;
    if now != url {
        return Err(UNAVAILABLE.into());
    }
    if sign_in::asks(page, &now).await? {
        return Ok(closed(&now));
    }
    let text = found["text"].as_str().unwrap_or("");
    Ok(PageText {
        url: url.to_string(),
        title: page.title().chars().take(MOST_TITLE).collect(),
        text: text.chars().take(MOST_TEXT).collect(),
        truncated: found["truncated"] == true || text.chars().count() > MOST_TEXT,
        sign_in: false,
    })
}

#[tauri::command]
pub async fn browser_page_text(
    caller: Webview,
    app: AppHandle,
    request: PageTextRequest,
) -> Result<PageText, String> {
    let owner = caller.label().to_owned();
    if !app_windows::is_person_window(&owner) || !permitted(&app, &owner, &request) {
        return Err(UNAVAILABLE.into());
    }
    let page = AgentPage::open(&app, &request.id)?;
    tokio::time::timeout(WAIT, read_page(&page))
        .await
        .map_err(|_| UNAVAILABLE.to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str) -> PageTextRequest {
        PageTextRequest {
            id: id.to_owned(),
            scope_id: format!("web-{id}"),
        }
    }

    fn session(id: &str, store: Option<&str>) -> BrowserSession {
        BrowserSession {
            scope_id: format!("web-{id}"),
            profile: Some("mine".to_owned()),
            store_id: store.map(str::to_owned),
            ..BrowserSession::default()
        }
    }

    #[test]
    fn only_the_persons_own_kept_tabs_are_read() {
        let open = session("page-1", Some("store"));
        assert!(readable(&request("page-1"), "mine", Some(&open)));
        assert!(!readable(&request("page-1"), "other", Some(&open)));
        assert!(!readable(&request("page-1"), "mine", None));
        // A private tab has no store of its own.
        let private = session("page-1", None);
        assert!(!readable(&request("page-1"), "mine", Some(&private)));
        let agents = session("agent-1", Some("store"));
        assert!(!readable(&request("agent-1"), "mine", Some(&agents)));
    }
}
