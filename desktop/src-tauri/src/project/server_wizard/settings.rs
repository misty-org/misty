//! The server's own settings files, as its settings checker reads them.

use base64::Engine as _;

use super::checks::script;
use super::Problem;

const USUAL_ROOT: &str = "~/.misty/rel/1.0.0";
const HOME: &str = "~/.misty/";

/// What goes on the server. Everything travels through stdin, so nothing secret is ever on a command line.
pub(super) struct Upload {
    pub(super) script: String,
    pub(super) input: Vec<u8>,
}

fn heading(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix('[')?
        .strip_suffix(']')
        .map(str::trim)
}

fn named(line: &str) -> Option<&str> {
    let line = line.trim();
    (!line.starts_with(['#', ';', '[']))
        .then(|| line.split_once('='))
        .flatten()
        .map(|(name, _)| name.trim())
}

fn value_in(conf: &str, section: &str, name: &str) -> Option<String> {
    let mut here = false;
    let mut found = None;
    for line in conf.lines() {
        if let Some(heading) = heading(line) {
            here = heading == section;
        } else if here && named(line) == Some(name) {
            found = line
                .split_once('=')
                .map(|(_, value)| value.trim().trim_matches(['"', '\'']).to_owned());
        }
    }
    found.filter(|value| !value.is_empty())
}

/// The file with one value set. Everything else in it, comments too, stays as it was.
fn with_value(conf: &str, section: &str, name: &str, value: &str) -> String {
    let set = format!("{name} = {value}");
    let mut lines: Vec<String> = Vec::new();
    let (mut here, mut end, mut done) = (false, None, false);
    for line in conf.lines() {
        if let Some(heading) = heading(line) {
            here = heading == section;
        } else if here && named(line) == Some(name) {
            // The checker takes the last of two, so only one may stay.
            if !done {
                lines.push(set.clone());
                done = true;
            }
            end = Some(lines.len());
            continue;
        }
        lines.push(line.to_owned());
        if here && !line.trim().is_empty() {
            end = Some(lines.len());
        }
    }
    match (done, end) {
        (true, _) => {}
        (false, Some(end)) => lines.insert(end, set),
        (false, None) => {
            if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            lines.push(set);
        }
    }
    lines.join("\n") + "\n"
}

/// The folder the provider files go in, from the file or the usual one. It is always inside `~/.misty`.
fn root_of(conf: &str) -> Result<String, Problem> {
    let Some(root) = value_in(conf, "metadata", "MISTY_ROOT") else {
        return Ok(USUAL_ROOT.to_owned());
    };
    // Written by a shell that already filled in the home folder.
    let inside = root
        .strip_prefix(HOME)
        .or_else(|| root.split_once("/.misty/").map(|(_, inside)| inside))
        .unwrap_or_default()
        .trim_end_matches('/');
    let fine = !inside.is_empty()
        && inside.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
        });
    if fine {
        Ok(format!("{HOME}{inside}"))
    } else {
        Err(Problem::new(
            "MISTY_ROOT in ~/.misty/misty.conf on the server isn\u{2019}t a folder Misty can use.",
            format!("Change it to {USUAL_ROOT} there, then try again."),
        ))
    }
}

/// The shell path of a provider file.
fn provider_file(root: &str, name: &str) -> String {
    let inside = root.strip_prefix(HOME).unwrap_or_default();
    format!("\"$HOME/.misty/{inside}/.env/server/{name}\"")
}

const PUT: &str = r#"umask 077
put() {
  IFS= read -r text || text=
  [ -n "$text" ] || return 0
  if [ "$2" = new ] && [ -s "$1" ]; then return 0; fi
  mkdir -p "${1%/*}" && printf '%s' "$text" | base64 -d > "$1.new" && chmod 600 "$1.new" && mv -f "$1.new" "$1" || no write
}
"#;

fn line(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(text) + "\n"
}

/// The script that sends the server's `misty.conf` back, for the changes to be made here.
pub(super) fn read_script() -> String {
    script(
        "f=\"$HOME/.misty/misty.conf\"\nif [ -f \"$f\" ]; then say \"conf=$(base64 < \"$f\" | tr -d '\\n')\"; fi\n",
    )
}

pub(super) fn read_conf(word: Option<&str>) -> String {
    word.and_then(|text| {
        base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .ok()
    })
    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    .unwrap_or_default()
}

/// The settings of a new server, or of one that is set up again. `token` may be empty to keep the one that is there.
pub(super) fn install(
    old: &str,
    hostname: &str,
    owner_email: Option<&str>,
    token: &str,
) -> Result<Upload, Problem> {
    let root = root_of(old)?;
    let mut conf = with_value(old, "metadata", "MISTY_ROOT", &root);
    for (section, name, usual) in [
        ("metadata", "MISTY_MANIFEST", "v1"),
        ("server", "MISTY_EMAIL", "off"),
        ("server", "MISTY_MIN_APP_VERSION", "0.0.0"),
    ] {
        if value_in(&conf, section, name).is_none() {
            conf = with_value(&conf, section, name, usual);
        }
    }
    conf = with_value(&conf, "server", "MISTY_URL", hostname);
    if let Some(email) = owner_email {
        conf = with_value(&conf, "server", "MISTY_OWNER_EMAIL", email);
    }
    let cloudflare = provider_file(&root, "cloudflare.env");
    let database = provider_file(&root, "database.env");
    let body = format!(
        "{PUT}put \"$HOME/.misty/misty.conf\"\nput {cloudflare}\nput {database} new\n[ -s {cloudflare} ] || no token\n"
    );
    let token = match token {
        "" => "\n".to_owned(),
        token => line(&format!("CLOUDFLARE_API_TOKEN='{token}'\n")),
    };
    let input = [
        line(&conf),
        token,
        line("DB_NAME='misty'\nDB_USER='misty_app'\nDB_MIGRATION_USER='misty'\n"),
    ]
    .concat();
    Ok(Upload {
        script: script(&body),
        input: input.into_bytes(),
    })
}

pub(super) fn google(old: &str, id: &str, secret: &str) -> Result<Upload, Problem> {
    let plain = |text: &str| {
        !text.is_empty()
            && text.len() <= 512
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    };
    if !plain(id) || !id.ends_with(".apps.googleusercontent.com") {
        return Err(Problem::new(
            "That isn\u{2019}t a Google client ID.",
            "Copy it from Clients in the Google Cloud console. It ends with .apps.googleusercontent.com.",
        ));
    }
    if !plain(secret) {
        return Err(Problem::new(
            "That isn\u{2019}t a Google client secret.",
            "Copy the whole secret from the same client in the Google Cloud console.",
        ));
    }
    let file = provider_file(&root_of(old)?, "oauth.env");
    Ok(Upload {
        script: script(&format!("{PUT}put {file}\n[ -s {file} ] || no write\n")),
        input: line(&format!(
            "GOOGLE_CLIENT_ID='{id}'\nGOOGLE_CLIENT_SECRET='{secret}'\n"
        ))
        .into_bytes(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "misty.example.com";

    #[test]
    fn writes_a_whole_file_when_there_is_none() {
        let conf = conf_after("");
        assert_eq!(
            conf,
            "[metadata]\nMISTY_ROOT = ~/.misty/rel/1.0.0\nMISTY_MANIFEST = v1\n\n[server]\nMISTY_EMAIL = off\n\
MISTY_MIN_APP_VERSION = 0.0.0\nMISTY_URL = misty.example.com\n"
        );
        // Doing it again changes nothing.
        assert_eq!(conf_after(&conf), conf);
    }

    fn conf_after(old: &str) -> String {
        let upload = install(old, HOST, None, "").unwrap();
        let text = String::from_utf8(upload.input).unwrap();
        read_conf(text.lines().next())
    }

    #[test]
    fn keeps_what_the_person_wrote_themselves() {
        let old = "# mine\n[metadata]\nMISTY_MANIFEST = v1\nMISTY_ROOT = \"/root/.misty/rel/2.0.0\"\n\n[server]\nMISTY_URL=old.example.com\n\
MISTY_URL = twice.example.com\nMISTY_EMAIL = on\n# a note\n\n[other]\nMISTY_URL = untouched\n";
        let conf = conf_after(old);
        assert!(conf.starts_with("# mine\n") && conf.contains("# a note\n"));
        assert_eq!(
            value_in(&conf, "server", "MISTY_EMAIL").as_deref(),
            Some("on")
        );
        assert_eq!(
            value_in(&conf, "server", "MISTY_URL").as_deref(),
            Some(HOST)
        );
        assert_eq!(
            value_in(&conf, "other", "MISTY_URL").as_deref(),
            Some("untouched")
        );
        assert_eq!(
            value_in(&conf, "metadata", "MISTY_ROOT").as_deref(),
            Some("~/.misty/rel/2.0.0")
        );
        assert!(!conf.contains("twice.example.com"));
    }

    #[test]
    fn the_settings_folder_never_leaves_mistys_own() {
        for root in [
            "~/.misty/../x",
            "/etc",
            "~/.misty/",
            "~/.misty/a b",
            "~/.misty/$(id)",
            "~/elsewhere",
        ] {
            let old = format!("[metadata]\nMISTY_ROOT = {root}\n");
            assert!(install(&old, HOST, None, "").is_err(), "{root}");
        }
    }

    #[test]
    fn a_secret_is_only_in_what_goes_through_stdin() {
        let upload = install(
            "",
            HOST,
            Some("ana@example.com"),
            "a-cloudflare-token-12345",
        )
        .unwrap();
        assert!(!upload.script.contains("a-cloudflare-token"));
        let input = String::from_utf8(upload.input).unwrap();
        let token = read_conf(input.lines().nth(1));
        assert_eq!(token, "CLOUDFLARE_API_TOKEN='a-cloudflare-token-12345'\n");
        let id = "123-abc.apps.googleusercontent.com";
        let upload = google("", id, "GOCSPX-secret_1").unwrap();
        assert!(!upload.script.contains("GOCSPX"));
        assert!(google("", "123", "GOCSPX-secret_1").is_err());
        assert!(google("", id, "a'; rm -rf /'").is_err());
    }
}
