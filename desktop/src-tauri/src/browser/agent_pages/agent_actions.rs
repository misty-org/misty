use crate::browser::*;

pub(in crate::browser) fn browser_target_observation(
    session: &BrowserSession,
    url: &url::Url,
) -> Value {
    let mut target = json!({"scopeId":session.scope_id,"origin":browser_page_origin(url),"accountIdentity":"unverified","trust":"host-observation","observedAt":Utc::now().to_rfc3339()});
    if let Some(profile) = session.profile.as_deref() {
        target["profileId"] = json!(profile);
    }
    target
}
