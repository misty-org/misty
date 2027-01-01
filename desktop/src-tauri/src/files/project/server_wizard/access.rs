//! What only the owner gets from their server: the recovery secret and the one-time owner code. Neither is kept, put
//! in an event or written to a log here.

use std::time::Duration;

use serde::Serialize;

use super::checks::{not_installed, script};
use super::remote::{Host, Ran};

const LIMIT: Duration = Duration::from_secs(90);
/// How long the server takes the code.
const CODE_MINUTES: u32 = 30;

const RECOVERY: &str = r#"cd "$code" 2>/dev/null && [ -f compose.yml ] || no missing
say "address=$(address)"
dk compose run --rm --no-deps -T --entrypoint cat setup /run/misty/secrets/server-secret || no secret
echo
"#;

/// The program reads its settings the same way the running server does.
const OWNER_CODE: &str = r#"cd "$code" 2>/dev/null && [ -f compose.yml ] || no missing
say "address=$(address)"
dk compose exec -T api /bin/sh -ec 'set -a; . /run/misty/secrets/server.env; . /run/misty/settings/env; set +a; exec /usr/local/bin/misty-server owner-code' || no code
"#;

/// It has no `Debug` on purpose, so the secret can't be printed by accident.
#[derive(Serialize)]
pub struct Recovery {
    pub(super) secret: String,
    pub(super) hostname: String,
}

#[derive(Serialize)]
pub struct OwnerCode {
    code: String,
    url: String,
    minutes: u32,
}

/// Runs a script without passing on anything it prints.
async fn ask(host: &Host, address: &str, body: &str) -> Result<Ran, String> {
    let ran = host
        .run(&script(body), None, LIMIT, &mut |_| {})
        .await
        .map_err(|trouble| trouble.problem(address).sentence())?;
    if ran.word("failed") == Some("missing") {
        return Err(not_installed(address).sentence());
    }
    Ok(ran)
}

pub(super) fn secret_in(said: &str) -> Option<&str> {
    said.lines().map(str::trim).rev().find(|line| {
        (32..=256).contains(&line.len())
            && line.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'-' | b'_')
            })
    })
}

pub(super) async fn recovery(host: &Host, address: &str) -> Result<Recovery, String> {
    let ran = ask(host, address, RECOVERY).await?;
    let secret = secret_in(&ran.said).filter(|_| ran.ok).ok_or(
        "The server didn\u{2019}t give its recovery secret. Check that the install finished, then try again.",
    )?;
    Ok(Recovery {
        secret: secret.to_owned(),
        hostname: ran.word("address").unwrap_or_default().to_owned(),
    })
}

/// What the recovery file says, for someone who finds it years later.
pub(super) fn recovery_file(recovery: &Recovery, day: &str) -> String {
    format!(
        "Misty server recovery secret\n\nServer: https://{}\nSaved: {day}\n\nMISTY_SERVER_SECRET={}\n\n\
Keep this file somewhere safe that isn\u{2019}t the server, such as a password manager.\n\
If the server is lost, its backups and second factors can\u{2019}t be read again without this secret.\n\
Anyone who has it can read them too, so don\u{2019}t share it.\n",
        recovery.hostname, recovery.secret,
    )
}

/// The code is in readable groups, such as `ABCD-EFGH-…`.
pub(super) fn code_in(said: &str) -> Option<&str> {
    said.lines()
        .rev()
        .flat_map(str::split_whitespace)
        .find(|word| {
            let groups: Vec<&str> = word.split('-').collect();
            groups.len() >= 4
                && groups.iter().all(|group| {
                    (4..=8).contains(&group.len())
                        && group.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
        })
}

pub(super) async fn owner_code(host: &Host, address: &str) -> Result<OwnerCode, String> {
    let ran = ask(host, address, OWNER_CODE).await?;
    if let Some(code) = code_in(&ran.said).filter(|_| ran.ok) {
        return Ok(OwnerCode {
            code: code.to_owned(),
            url: format!("https://{}", ran.word("address").unwrap_or_default()),
            minutes: CODE_MINUTES,
        });
    }
    let said = format!("{}\n{}", ran.errors, ran.said).to_ascii_lowercase();
    Err(if said.contains("owner") && said.contains("already") {
        "This server already has an owner. Sign in with that account.".into()
    } else {
        "The server didn\u{2019}t make an owner code. Update the server, then try again.".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_code_and_nothing_that_only_looks_like_one() {
        let said = "misty-setup:address=misty.example.com\nYour owner code (30 minutes, once):\n\n  ABCD-EFGH-JKLM-NPQR-STUV-WXYZ-2345-6789\n";
        assert_eq!(
            code_in(said),
            Some("ABCD-EFGH-JKLM-NPQR-STUV-WXYZ-2345-6789")
        );
        for other in [
            "",
            "well-known",
            "2026-12-26",
            "one-time-owner-code",
            "a-b-c-d",
        ] {
            assert_eq!(code_in(other), None, "{other}");
        }
    }

    #[test]
    fn finds_the_secret_among_what_docker_says() {
        let secret = "q83vEjRWeJCrze8SNFZ4kKvN7xI0VniQq83vEjRWeJA=";
        let said = format!("misty-setup:address=misty.example.com\n Container misty-setup-run Creating\n{secret}\n\n");
        assert_eq!(secret_in(&said), Some(secret));
        assert_eq!(secret_in("misty-setup:address=misty.example.com\n"), None);
    }

    #[test]
    fn the_file_says_what_it_is_for() {
        let recovery = Recovery {
            secret: "the-secret".into(),
            hostname: "misty.example.com".into(),
        };
        let file = recovery_file(&recovery, "2026-12-26");
        for words in [
            "https://misty.example.com",
            "MISTY_SERVER_SECRET=the-secret",
            "2026-12-26",
        ] {
            assert!(file.contains(words), "{words}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn asks_the_server_and_says_why_it_refused() {
        let server = crate::project::server_wizard::remote::tests::FakeServer::new();
        let host = server.host().await;
        server.program("id", "echo 0\n");
        assert!(owner_code(&host, "root@shop").await.is_err());
        server.write("home/misty-server/compose.yml", "name: misty\n");
        server.write(
            "home/.misty/misty.conf",
            "[server]\nMISTY_URL = misty.example.com\n",
        );
        server.program("docker", "echo 'Code: ABCD-EFGH-JKLM-NPQR'\n");
        let made = owner_code(&host, "root@shop").await.unwrap();
        assert_eq!(
            (made.code.as_str(), made.url.as_str()),
            ("ABCD-EFGH-JKLM-NPQR", "https://misty.example.com")
        );
        server.program(
            "docker",
            "echo 'this server already has an owner' >&2\nexit 1\n",
        );
        let refused = owner_code(&host, "root@shop").await.err().unwrap();
        assert!(refused.contains("already has an owner"));
        assert!(recovery(&host, "root@shop").await.is_err());
    }
}
