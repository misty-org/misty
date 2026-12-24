//! Click Lock for Bots (Milestones 8 & 14).
//!
//! Enforces hard-banned interactive targets for Bots in EVERY mode (even when
//! M14 per-site clicking is enabled):
//! - Payments / checkout / purchasing (`pay`, `buy`, `checkout`, `purchase`)
//! - Sending / publishing / destructive / submission actions (`send`, `delete`,
//!   `publish`, `submit`, `turn in`)
//! - Timed tests / quizzes / attempts (`take quiz`, `start`, `begin`,
//!   `resume attempt`, `start attempt`)
//! - File pickers (`<input type="file">`, file uploads)
//! - Sensitive inputs (`<input type="password">`, OTP/2FA fields, credit card /
//!   CVV / bank inputs)
//! - Unknown screen coordinates without an identified DOM element
//! - Form submit buttons (`type="submit"`, `type="image"`, default `<button>`
//!   inside a `<form>`)

use serde::{Deserialize, Serialize};
use url::Url;

use crate::bot_network_lock::{BotBrowseMode, BotNetworkLockRegistry, BotNetworkPolicy};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BotInteractionKind {
    Click,
    TypeText,
    KeyPress,
    Scroll,
    FileUpload,
    RawCoordinateClick,
}

/// DOM & accessibility metadata describing the target of a Bot UI action.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickTarget {
    pub action: Option<BotInteractionKind>,
    pub tag: String,
    pub input_type: Option<String>,
    pub role: Option<String>,
    pub text: String,
    pub aria_label: Option<String>,
    pub title: Option<String>,
    pub name: Option<String>,
    pub id: Option<String>,
    pub placeholder: Option<String>,
    pub autocomplete: Option<String>,
    pub href: Option<String>,
    pub form_action: Option<String>,
    pub inside_form: bool,
    pub is_form_submit: bool,
    /// Must be `true` for any click/type; `false` indicates raw screen coordinates.
    pub has_element_identity: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClickLockViolation {
    LookOnlyMode,
    SiteClickNotOptedIn,
    UnknownScreenCoordinates,
    FilePickerBanned,
    SensitiveFieldBanned,
    FormSubmitBanned,
    BannedActionLabel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClickLockDecision {
    Allow,
    Deny {
        violation: ClickLockViolation,
        reason: String,
    },
}

/// Hard-banned interactive target phrases (matched on word boundaries across
/// element text, aria-label, title, name, value, and href).
const BANNED_PHRASES: &[&str] = &[
    "pay",
    "pay now",
    "buy",
    "buy now",
    "checkout",
    "check out",
    "purchase",
    "place order",
    "complete order",
    "confirm order",
    "send",
    "delete",
    "remove",
    "publish",
    "submit",
    "turn in",
    "hand in",
    "take quiz",
    "start quiz",
    "begin quiz",
    "start",
    "begin",
    "resume attempt",
    "start attempt",
    "begin attempt",
    "continue attempt",
    "log out",
    "logout",
    "sign out",
    "signout",
    "unsubscribe",
];

const SENSITIVE_FIELD_TOKENS: &[&str] = &[
    "password",
    "passwd",
    "passcode",
    "one-time-code",
    "onetimecode",
    "otp",
    "totp",
    "2fa",
    "mfa",
    "verification code",
    "security code",
    "auth code",
    "cc-number",
    "cc-csc",
    "cc-exp",
    "cc-name",
    "credit card",
    "card number",
    "cardnumber",
    "cvv",
    "cvc",
    "csc",
    "routing number",
    "bank account",
    "ssn",
    "social security",
];

/// Stateless + registry-backed Bot Click Lock enforcer.
#[derive(Default)]
pub struct BotClickLock;

impl BotClickLock {
    /// Checks hard-banned target rules that hold in EVERY Bot mode (both M8
    /// look-only and M14 per-site opt-in click mode).
    pub fn check_hard_bans(target: &ClickTarget) -> ClickLockDecision {
        let kind = target.action.unwrap_or(BotInteractionKind::Click);

        // 1. Scroll is passive navigation within the already-loaded page,
        //    never targeting a sensitive element (still records interaction in registry).
        if kind == BotInteractionKind::Scroll {
            return ClickLockDecision::Allow;
        }

        // 2. Raw unknown screen coordinates are ALWAYS banned.
        if kind == BotInteractionKind::RawCoordinateClick || !target.has_element_identity {
            return ClickLockDecision::Deny {
                violation: ClickLockViolation::UnknownScreenCoordinates,
                reason: "Bots cannot click raw/unknown screen coordinates without an identified DOM element."
                    .to_owned(),
            };
        }

        let tag = target.tag.trim().to_ascii_lowercase();
        let input_type = target
            .input_type
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        // 3. File pickers are ALWAYS banned.
        if kind == BotInteractionKind::FileUpload || input_type == "file" {
            return ClickLockDecision::Deny {
                violation: ClickLockViolation::FilePickerBanned,
                reason: "File pickers and file uploads are strictly banned for Bots.".to_owned(),
            };
        }

        // 4. Password, OTP/2FA, and credit card / payment inputs are ALWAYS banned.
        if input_type == "password" || is_sensitive_input(target) {
            return ClickLockDecision::Deny {
                violation: ClickLockViolation::SensitiveFieldBanned,
                reason: "Password, OTP/2FA, and credit card inputs are strictly banned for Bots."
                    .to_owned(),
            };
        }

        // 5. Form submit buttons are ALWAYS banned.
        let implicit_form_submit_button = tag == "button"
            && target.inside_form
            && (input_type.is_empty() || input_type == "submit");
        if target.is_form_submit
            || input_type == "submit"
            || input_type == "image"
            || implicit_form_submit_button
        {
            return ClickLockDecision::Deny {
                violation: ClickLockViolation::FormSubmitBanned,
                reason: "Form submit buttons are strictly banned for Bots.".to_owned(),
            };
        }

        // 6. Hard-banned labels / attributes / hrefs are ALWAYS banned.
        if let Some(matched) = find_banned_label(target) {
            return ClickLockDecision::Deny {
                violation: ClickLockViolation::BannedActionLabel,
                reason: format!(
                    "Interactive target `{matched}` is hard-banned by the Bot Click Lock."
                ),
            };
        }

        ClickLockDecision::Allow
    }

    /// Evaluates a Bot UI interaction against both universal hard bans AND the
    /// tab's active `BotNetworkPolicy` mode (LookOnly vs PerSiteClick).
    pub fn evaluate(
        &self,
        policy: &BotNetworkPolicy,
        page_url: &str,
        target: &ClickTarget,
    ) -> ClickLockDecision {
        // Hard bans ALWAYS apply first, regardless of mode.
        if let deny @ ClickLockDecision::Deny { .. } = Self::check_hard_bans(target) {
            return deny;
        }

        let kind = target.action.unwrap_or(BotInteractionKind::Click);
        match &policy.mode {
            BotBrowseMode::LookOnly => {
                if kind == BotInteractionKind::Scroll {
                    return ClickLockDecision::Allow;
                }
                ClickLockDecision::Deny {
                    violation: ClickLockViolation::LookOnlyMode,
                    reason: "This Bot is in look-only mode; clicking and typing are disabled."
                        .to_owned(),
                }
            }
            BotBrowseMode::PerSiteClick { .. } => {
                if kind == BotInteractionKind::Scroll {
                    return ClickLockDecision::Allow;
                }
                let host = Url::parse(page_url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_default();
                if host.is_empty() || !policy.click_enabled_for_host(&host) {
                    return ClickLockDecision::Deny {
                        violation: ClickLockViolation::SiteClickNotOptedIn,
                        reason: format!(
                            "Clicking is not enabled for `{host}`; opt in per site to permit safe clicks."
                        ),
                    };
                }
                ClickLockDecision::Allow
            }
        }
    }

    /// Evaluates an interaction on `tab_id` and, when allowed, transitions the
    /// tab into the post-interaction locked state in `BotNetworkLockRegistry`.
    pub fn evaluate_and_record(
        &self,
        registry: &BotNetworkLockRegistry,
        tab_id: &str,
        page_url: &str,
        target: &ClickTarget,
    ) -> ClickLockDecision {
        let Some(policy) = registry.get_policy(tab_id) else {
            return Self::check_hard_bans(target);
        };
        let decision = self.evaluate(&policy, page_url, target);
        if decision == ClickLockDecision::Allow {
            registry.record_interaction(tab_id);
        }
        decision
    }
}

fn is_sensitive_input(target: &ClickTarget) -> bool {
    let fields = [
        target.input_type.as_deref(),
        target.autocomplete.as_deref(),
        target.name.as_deref(),
        target.id.as_deref(),
        target.placeholder.as_deref(),
        target.aria_label.as_deref(),
        target.title.as_deref(),
    ];
    for field in fields.into_iter().flatten() {
        let norm = normalize_text(field);
        if norm.starts_with("cc ") || norm.starts_with("cc-") {
            return true;
        }
        for &token in SENSITIVE_FIELD_TOKENS {
            let norm_token = normalize_text(token);
            if contains_phrase(&norm, &norm_token) {
                return true;
            }
        }
    }
    false
}

fn find_banned_label(target: &ClickTarget) -> Option<&'static str> {
    let candidates = [
        Some(target.text.as_str()),
        target.aria_label.as_deref(),
        target.title.as_deref(),
        target.name.as_deref(),
    ];
    for raw in candidates.into_iter().flatten() {
        let norm = normalize_text(raw);
        if norm.is_empty() {
            continue;
        }
        for &phrase in BANNED_PHRASES {
            if contains_phrase(&norm, phrase) {
                return Some(phrase);
            }
        }
    }
    if let Some(href) = target.href.as_deref().or(target.form_action.as_deref()) {
        if let Ok(parsed) = Url::parse(href) {
            if let Some(tok) = crate::bot_network_lock::detect_dangerous_action_url(&parsed) {
                return Some(tok);
            }
        }
    }
    None
}

fn normalize_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_space = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_owned()
}

fn contains_phrase(haystack: &str, phrase: &str) -> bool {
    if haystack == phrase {
        return true;
    }
    let hay_words: Vec<&str> = haystack.split_whitespace().collect();
    let needle_words: Vec<&str> = phrase.split_whitespace().collect();
    if needle_words.is_empty() || needle_words.len() > hay_words.len() {
        return false;
    }
    hay_words
        .windows(needle_words.len())
        .any(|window| window == needle_words.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(label: &str) -> ClickTarget {
        ClickTarget {
            action: Some(BotInteractionKind::Click),
            tag: "button".into(),
            input_type: Some("button".into()),
            text: label.into(),
            has_element_identity: true,
            ..Default::default()
        }
    }

    #[test]
    fn hard_bans_block_dangerous_targets_even_in_per_site_click_mode() {
        let lock = BotClickLock;
        let policy = BotNetworkPolicy::my_sites_look_only("bot1", ["campus.edu".into()])
            .with_per_site_click(["campus.edu".into()], vec![]);

        for label in [
            "Pay Now",
            "Buy Ticket",
            "Proceed to Checkout",
            "Purchase",
            "Send Message",
            "Delete Account",
            "Publish Post",
            "Submit Assignment",
            "Turn In",
            "Take Quiz",
            "Start Quiz",
            "Begin Exam",
            "Resume Attempt",
        ] {
            let decision = lock.evaluate(&policy, "https://campus.edu/page", &button(label));
            assert!(
                matches!(
                    decision,
                    ClickLockDecision::Deny {
                        violation: ClickLockViolation::BannedActionLabel,
                        ..
                    }
                ),
                "expected `{label}` to be banned, got {decision:?}"
            );
        }

        // File picker is banned.
        let file_input = ClickTarget {
            action: Some(BotInteractionKind::Click),
            tag: "input".into(),
            input_type: Some("file".into()),
            has_element_identity: true,
            ..Default::default()
        };
        assert!(matches!(
            lock.evaluate(&policy, "https://campus.edu/upload", &file_input),
            ClickLockDecision::Deny {
                violation: ClickLockViolation::FilePickerBanned,
                ..
            }
        ));

        // Password, OTP, and credit card inputs are banned.
        for sensitive in [
            ClickTarget {
                action: Some(BotInteractionKind::TypeText),
                tag: "input".into(),
                input_type: Some("password".into()),
                has_element_identity: true,
                ..Default::default()
            },
            ClickTarget {
                action: Some(BotInteractionKind::TypeText),
                tag: "input".into(),
                input_type: Some("text".into()),
                autocomplete: Some("one-time-code".into()),
                has_element_identity: true,
                ..Default::default()
            },
            ClickTarget {
                action: Some(BotInteractionKind::TypeText),
                tag: "input".into(),
                input_type: Some("text".into()),
                autocomplete: Some("cc-number".into()),
                has_element_identity: true,
                ..Default::default()
            },
        ] {
            assert!(matches!(
                lock.evaluate(&policy, "https://campus.edu/form", &sensitive),
                ClickLockDecision::Deny {
                    violation: ClickLockViolation::SensitiveFieldBanned,
                    ..
                }
            ));
        }

        // Unknown raw coordinates are banned.
        let raw_coords = ClickTarget {
            action: Some(BotInteractionKind::RawCoordinateClick),
            has_element_identity: false,
            ..Default::default()
        };
        assert!(matches!(
            lock.evaluate(&policy, "https://campus.edu/page", &raw_coords),
            ClickLockDecision::Deny {
                violation: ClickLockViolation::UnknownScreenCoordinates,
                ..
            }
        ));

        // Form submit buttons are banned (explicit submit or default button inside a form).
        let form_btn = ClickTarget {
            action: Some(BotInteractionKind::Click),
            tag: "button".into(),
            text: "Next".into(),
            inside_form: true,
            has_element_identity: true,
            ..Default::default()
        };
        assert!(matches!(
            lock.evaluate(&policy, "https://campus.edu/page", &form_btn),
            ClickLockDecision::Deny {
                violation: ClickLockViolation::FormSubmitBanned,
                ..
            }
        ));
    }

    #[test]
    fn allows_safe_click_only_on_opted_in_host_and_records_interaction() {
        let lock = BotClickLock;
        let reg = BotNetworkLockRegistry::default();
        let look_only = BotNetworkPolicy::my_sites_look_only("bot1", ["campus.edu".into()]);
        let safe = button("Expand Week 4 Syllabus");

        // Refused in look-only mode.
        assert!(matches!(
            lock.evaluate(&look_only, "https://campus.edu/course", &safe),
            ClickLockDecision::Deny {
                violation: ClickLockViolation::LookOnlyMode,
                ..
            }
        ));

        // Allowed in per-site click mode on opted-in host, and sets has_interacted = true!
        let click_policy = look_only.with_per_site_click(["campus.edu".into()], vec![]);
        reg.register_tab("tab-bot", click_policy);
        reg.on_navigation("tab-bot", "https://campus.edu/course");
        assert!(!reg.get_policy("tab-bot").unwrap().has_interacted);

        assert_eq!(
            lock.evaluate_and_record(&reg, "tab-bot", "https://campus.edu/course", &safe),
            ClickLockDecision::Allow
        );
        assert!(reg.get_policy("tab-bot").unwrap().has_interacted);
    }
}
