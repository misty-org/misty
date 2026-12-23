//! Takes sign-ins out of what programs say, before it is shown, kept or sent to another device.

use std::sync::LazyLock;

use regex::Regex;

static IN_ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(https?://)[^/\s@]+@").unwrap());
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:gh[pousr]_|github_pat_|gl[a-z]{2,5}-)[a-z0-9_.-]{12,}|\b(?:bearer|basic|token)\s+[a-z0-9_.=+/-]{16,}",
    )
    .unwrap()
});

/// An address without the name and password in it. The `git@` of an SSH address stays.
pub fn address(url: &str) -> String {
    IN_ADDRESS.replace_all(url, "$1").into_owned()
}

pub fn words(text: &str) -> String {
    TOKEN.replace_all(&address(text), "[removed]").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_out_sign_ins_and_leaves_the_rest() {
        let secret = format!("gh{}_{}", 'o', "a1B2".repeat(9));
        assert_eq!(
            words(&format!(
                "fatal: https://me:{secret}@github.com/a/b.git: 403, used {secret}"
            )),
            "fatal: https://github.com/a/b.git: 403, used [removed]"
        );
        assert_eq!(
            words(&format!("Authorization: Bearer {}", "x".repeat(40))),
            "Authorization: [removed]"
        );
        for plain in [
            "git@github.com:a/b.git",
            "ssh://git@host/a/b.git",
            "https://github.com/a/b/pull/7",
            "GraphQL: token expired (addComment)",
        ] {
            assert_eq!(words(plain), plain);
        }
    }
}
