use std::{
    env, fs,
    path::{Component, Path, PathBuf},
};

fn misty_root() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".misty"))
}

struct Conf {
    root: Option<String>,
    sections: Vec<(String, String, String)>,
}

pub fn path() -> Option<PathBuf> {
    misty_root().map(|misty| misty.join("misty.conf"))
}

fn read() -> Option<Conf> {
    read_from(&path()?)
}

fn read_from(path: &Path) -> Option<Conf> {
    let text = fs::read_to_string(path).ok()?;
    let mut conf = Conf {
        root: None,
        sections: Vec::new(),
    };
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or_default().trim();
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            section = name.trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), unquote(value.trim()));
        if section == "metadata" && key == "misty.root" {
            conf.root = Some(value.to_owned());
        } else if !key.is_empty() {
            conf.sections
                .push((section.clone(), key.to_owned(), value.to_owned()));
        }
    }
    Some(conf)
}

fn unquote(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    value
}

pub fn data_folder() -> PathBuf {
    let Some(misty) = misty_root() else {
        return PathBuf::from(".misty/dev/default");
    };
    let fallback = misty.join("dev").join("default");
    let Some(root) = read().and_then(|conf| conf.root) else {
        return fallback;
    };
    let full = match root.strip_prefix("~/") {
        Some(rest) => misty
            .parent()
            .map_or(PathBuf::from(rest), |home| home.join(rest)),
        None => PathBuf::from(&root),
    };
    if allowed(&misty, &full) {
        full
    } else {
        fallback
    }
}

fn allowed(misty: &Path, folder: &Path) -> bool {
    let Ok(rest) = folder.strip_prefix(misty) else {
        return false;
    };
    let parts: Vec<_> = rest.components().collect();
    let [Component::Normal(kind), Component::Normal(name)] = parts.as_slice() else {
        return false;
    };
    let name = name.to_string_lossy();
    (*kind == "dev" || *kind == "rel")
        && !name.is_empty()
        && !name.chars().all(|c| c == '.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && [misty.join(kind), folder.to_path_buf()]
            .iter()
            .all(|step| !fs::symlink_metadata(step).is_ok_and(|meta| meta.file_type().is_symlink()))
}

pub fn server_env_dir() -> PathBuf {
    env::var_os("MISTY_ENV_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| data_folder().join(".env").join("server"))
}

pub(crate) fn looks_secret(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["_KEY", "_TOKEN", "_SECRET", "_PASSWORD", "_PASS"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
        || ["PRIVATE", "SECRET", "PASSWORD", "SIGNING_KEY"]
            .iter()
            .any(|word| name.contains(word))
}

pub fn apply_defaults(section: &str) {
    let Some(conf) = read() else {
        return;
    };
    for (_, name, value) in conf
        .sections
        .iter()
        .filter(|(found, _, _)| found == section)
    {
        if looks_secret(name) {
            eprintln!("misty.conf: [{section}] {name} looks like a secret; keep it in .env");
            continue;
        }
        if env::var_os(name).is_none() {
            env::set_var(name, value);
        }
    }
}

pub fn section(path: &Path, section: &str) -> Vec<(String, String)> {
    read_from(path)
        .map(|conf| {
            conf.sections
                .into_iter()
                .filter(|(found, _, _)| found == section)
                .map(|(_, name, value)| (name, value))
                .collect()
        })
        .unwrap_or_default()
}

pub fn write_values(
    path: &Path,
    section: &str,
    values: &[(&str, String)],
    replace: bool,
) -> anyhow::Result<Vec<String>> {
    for (name, value) in values {
        if value.contains(['\n', '\r', '\0', '#']) || name.contains(['=', '#', '[', ']']) {
            anyhow::bail!("{name} can't be written to misty.conf: values are one line without #");
        }
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let header = |line: &str| {
        line.split('#')
            .next()
            .unwrap_or_default()
            .trim()
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .map(|name| name.trim().to_owned())
    };
    let key = |line: &str| {
        let line = line.split('#').next().unwrap_or_default();
        line.split_once('=')
            .map(|(key, _)| key.trim().to_owned())
            .filter(|key| !key.is_empty())
    };
    let mut start = lines
        .iter()
        .position(|line| header(line).as_deref() == Some(section));
    let mut written = Vec::new();
    for (name, value) in values {
        let entry = format!("{name}={value}");
        let Some(begin) = start else {
            if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            start = Some(lines.len() - 1);
            lines.push(entry);
            written.push((*name).to_owned());
            continue;
        };
        let end = lines[begin + 1..]
            .iter()
            .position(|line| header(line).is_some())
            .map_or(lines.len(), |offset| begin + 1 + offset);
        let found = (begin + 1..end).find(|index| key(&lines[*index]).as_deref() == Some(*name));
        match found {
            Some(index) => {
                let current = lines[index]
                    .split('#')
                    .next()
                    .unwrap_or_default()
                    .split_once('=')
                    .map(|(_, current)| unquote(current.trim()).to_owned())
                    .unwrap_or_default();
                if replace && current != *value {
                    lines[index] = entry;
                    written.push((*name).to_owned());
                }
            }
            None => {
                let last = (begin + 1..end)
                    .rev()
                    .find(|index| !lines[*index].trim().is_empty())
                    .unwrap_or(begin);
                lines.insert(last + 1, entry);
                written.push((*name).to_owned());
            }
        }
    }
    if !written.is_empty() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, lines.join("\n") + "\n")?;
    }
    Ok(written)
}

pub fn point_server_env_dir() {
    if env::var_os("MISTY_ENV_DIR").is_none() {
        env::set_var("MISTY_ENV_DIR", server_env_dir());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dev_and_release_folders_in_misty_are_allowed() {
        let misty = Path::new("/home/me/.misty");
        assert!(allowed(misty, &misty.join("dev/default")));
        assert!(allowed(misty, &misty.join("rel/0.2.0")));
        for outside in ["dev", "shared/engines", "dev/../x", "dev/a/b"] {
            assert!(!allowed(misty, &misty.join(outside)), "{outside}");
        }
        assert!(!allowed(misty, Path::new("/tmp/.misty/dev/a")));
        assert!(looks_secret("GOOGLE_CLIENT_SECRET"));
        assert!(looks_secret("OPENAI_API_KEY"));
        assert!(!looks_secret("DB_NAME"));
    }

    #[test]
    fn misty_conf_picks_the_data_folder_and_the_defaults() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let misty = home.join(".misty");
        let names = [
            "HOME",
            "MISTY_ENV_DIR",
            "MISTY_CONF_TEST_VALUE",
            "MISTY_CONF_TEST_TOKEN",
            "MISTY_CONF_TEST_KEPT",
            "MISTY_CONF_TEST_OTHER",
        ];
        crate::test_support::keeping_env(&names, || {
            for name in &names[2..] {
                env::remove_var(name);
            }
            env::set_var("HOME", &home);
            assert_eq!(data_folder(), misty.join("dev/default"));
            apply_defaults("cli");
            fs::create_dir_all(&misty).unwrap();
            let conf = |root: &str| {
                fs::write(
                    misty.join("misty.conf"),
                    format!(
                        "# Misty\n[metadata]\nmisty.root = {root} # where\n\n[cli]\nMISTY_CONF_TEST_VALUE='hello'\nMISTY_CONF_TEST_TOKEN=secret\nMISTY_CONF_TEST_KEPT=new\nno pair here\n= empty\n[server]\nMISTY_CONF_TEST_OTHER=x\n"
                    ),
                )
                .unwrap();
            };
            conf("\"~/.misty/rel/0.2.0\"");
            assert_eq!(data_folder(), misty.join("rel/0.2.0"));
            env::set_var("MISTY_CONF_TEST_KEPT", "old");
            apply_defaults("cli");
            assert_eq!(env::var("MISTY_CONF_TEST_VALUE").unwrap(), "hello");
            assert!(env::var_os("MISTY_CONF_TEST_TOKEN").is_none());
            assert_eq!(env::var("MISTY_CONF_TEST_KEPT").unwrap(), "old");
            assert!(env::var_os("MISTY_CONF_TEST_OTHER").is_none());

            env::remove_var("MISTY_ENV_DIR");
            let expected = misty.join("rel/0.2.0/.env/server");
            assert_eq!(server_env_dir(), expected);
            point_server_env_dir();
            assert_eq!(
                PathBuf::from(env::var_os("MISTY_ENV_DIR").unwrap()),
                expected
            );
            env::set_var("MISTY_ENV_DIR", "/elsewhere");
            point_server_env_dir();
            assert_eq!(env::var("MISTY_ENV_DIR").unwrap(), "/elsewhere");

            conf(&format!("'{}'", misty.join("dev/mine").display()));
            assert_eq!(data_folder(), misty.join("dev/mine"));
            conf("/tmp/outside");
            assert_eq!(data_folder(), misty.join("dev/default"));
            conf("~/.misty/dev/../../escape");
            assert_eq!(data_folder(), misty.join("dev/default"));
            #[cfg(unix)]
            {
                let target = home.join("target");
                fs::create_dir_all(&target).unwrap();
                std::os::unix::fs::symlink(&target, misty.join("rel")).unwrap();
                conf("~/.misty/rel/linked");
                assert_eq!(data_folder(), misty.join("dev/default"));
            }
            fs::write(misty.join("misty.conf"), "[cli]\nMISTY_CONF_TEST_VALUE=x\n").unwrap();
            assert_eq!(data_folder(), misty.join("dev/default"));
        });
    }

    #[test]
    fn values_are_written_into_their_section_and_kept_unless_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("misty.conf");
        let added = write_values(&path, "server", &[("A", "1".to_owned())], false).unwrap();
        assert_eq!(added, ["A"]);
        fs::write(
            &path,
            "[metadata]\nmisty.root = ~/.misty/dev/default\n\n[server]\nA=1 # kept\n\n[cli]\nB=2\n",
        )
        .unwrap();
        let added = write_values(
            &path,
            "server",
            &[("A", "9".to_owned()), ("C", "{\"x\":1}".to_owned())],
            false,
        )
        .unwrap();
        assert_eq!(added, ["C"]);
        assert_eq!(
            section(&path, "server"),
            [
                ("A".to_owned(), "1".to_owned()),
                ("C".to_owned(), "{\"x\":1}".to_owned())
            ]
        );
        assert_eq!(section(&path, "cli"), [("B".to_owned(), "2".to_owned())]);
        assert_eq!(
            write_values(&path, "server", &[("A", "9".to_owned())], true).unwrap(),
            ["A"]
        );
        assert_eq!(
            section(&path, "server")[0],
            ("A".to_owned(), "9".to_owned())
        );
        assert!(write_values(&path, "server", &[("A", "a#b".into())], true).is_err());
        let other = folder.path().join("other.conf");
        write_values(
            &other,
            "server",
            &[("A", "1".to_owned()), ("B", "2".to_owned())],
            false,
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "[server]\nA=1\nB=2\n");
    }

    #[test]
    fn values_lose_one_pair_of_matching_quotes() {
        assert_eq!(unquote("\"a b\""), "a b");
        assert_eq!(unquote("'a'"), "a");
        assert_eq!(unquote("\"a'"), "\"a'");
        assert_eq!(unquote("plain"), "plain");
    }
}
