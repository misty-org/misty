//! Buttons no Bot presses and fields no Bot fills in, by what they are called. The browser and a Bot's own computer
//! use the same words.

/// What a button does that only a person may do. Matched as whole words.
pub const BANNED_PHRASES: &[&str] = &[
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

/// What a field asks for that a Bot never types.
pub const SENSITIVE_FIELD_TOKENS: &[&str] = &[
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

/// Small letters, and one space for everything else between them.
pub fn plain(raw: &str) -> String {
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

/// Whether the words of `phrase` stand in `haystack` one after another. Both are plain already.
pub fn has_words(haystack: &str, phrase: &str) -> bool {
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

/// The word that makes a button one that no Bot presses.
pub fn banned(name: &str) -> Option<&'static str> {
    let name = plain(name);
    BANNED_PHRASES
        .iter()
        .find(|phrase| has_words(&name, phrase))
        .copied()
}

/// Whether a field asks for a password, a code, or the number of a card, an account or a person.
pub fn is_sensitive_field(name: &str) -> bool {
    let name = plain(name);
    name.starts_with("cc ")
        || SENSITIVE_FIELD_TOKENS
            .iter()
            .any(|token| has_words(&name, &plain(token)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_words_count_and_parts_of_words_do_not() {
        assert_eq!(banned("Pay $20"), Some("pay"));
        assert_eq!(banned("SEND message"), Some("send"));
        assert_eq!(banned("Sign-out"), Some("sign out"));
        for fine in ["Payload", "Sender settings", "Open", "", "Restart"] {
            assert_eq!(banned(fine), None, "{fine}");
        }
    }

    #[test]
    fn fields_for_secrets_are_known_by_their_names() {
        for name in [
            "Password",
            "cc-number",
            "Card number",
            "2FA",
            "Social security no.",
        ] {
            assert!(is_sensitive_field(name), "{name}");
        }
        for name in ["Title", "Accent", "Address"] {
            assert!(!is_sensitive_field(name), "{name}");
        }
    }
}
