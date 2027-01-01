use super::*;

const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIJb1sQvYkF4x4dQb3m0m9yqH3m3m9m2m1m0mNmMmLmKm";

/// A server that is only a folder here. Its `ssh` runs what it is given in this folder's `home`, with the programs in
/// its `bin` first.
#[cfg(unix)]
pub(in crate::files::project::server_wizard) struct FakeServer {
    pub(in crate::files::project::server_wizard) dir: tempfile::TempDir,
}

#[cfg(unix)]
impl FakeServer {
    pub(in crate::files::project::server_wizard) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["home", "bin", "misty"] {
            std::fs::create_dir(dir.path().join(folder)).unwrap();
        }
        let server = Self { dir };
        let at = server.dir.path().display();
        server.program(
            "../ssh",
            &format!(
                "if [ \"$1\" = -G ]; then printf 'hostname 203.0.113.5\\nport 2222\\nuserknownhostsfile ~/.ssh/known_hosts\\n'; exit 0; fi\n\
for last; do :; done\nprintf '%s\\n' \"$*\" >> '{at}/args'\n\
if [ -f '{at}/refuse' ]; then cat '{at}/refuse' >&2; exit 255; fi\n\
HOME='{at}/home' PATH='{at}/bin:/usr/bin:/bin' exec sh -c \"$last\"\n"
            ),
        );
        server.program(
            "../ssh-keyscan",
            &format!("echo '# 203.0.113.5:2222 SSH-2.0'\ncat '{at}/keys' 2>/dev/null\n"),
        );
        server
    }

    pub(in crate::files::project::server_wizard) fn program(&self, name: &str, script: &str) {
        use std::os::unix::fs::PermissionsExt as _;
        let path = self.dir.path().join("bin").join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    pub(in crate::files::project::server_wizard) fn write(&self, name: &str, text: &str) {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub(in crate::files::project::server_wizard) fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    pub(in crate::files::project::server_wizard) async fn host(&self) -> Host {
        Host::with(
            self.dir.path().join("ssh"),
            self.dir.path().join("ssh-keyscan"),
            "root@shop",
            &self.dir.path().join("misty"),
        )
        .await
        .unwrap()
    }
}

#[cfg(unix)]
#[tokio::test]
async fn what_is_secret_goes_through_stdin_and_never_on_the_command_line() {
    let server = FakeServer::new();
    let host = server.host().await;
    let mut lines = Vec::new();
    let ran = host
        .run(
            &format!("IFS= read -r t; echo working; echo problem >&2; echo \"{MARK}size=${{#t}}\"; echo {MARK}empty="),
            Some(b"a-secret-token\n"),
            LOOK_LIMIT,
            &mut |line| lines.push(line.to_owned()),
        )
        .await
        .unwrap();
    assert!(ran.ok);
    assert_eq!((ran.word("size"), ran.word("empty")), (Some("14"), None));
    lines.sort();
    assert_eq!(lines, ["problem", "working"]);
    let args = server.read("args");
    assert!(!args.contains("a-secret-token"));
    for option in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "server_wizard_known_hosts",
    ] {
        assert!(args.contains(option), "{option}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_lost_connection_is_told_apart_from_a_script_that_failed() {
    let server = FakeServer::new();
    let host = server.host().await;
    let failed = host.run("exit 3", None, LOOK_LIMIT, &mut |_| {}).await;
    assert!(!failed.unwrap().ok);
    let slow = host
        .run("sleep 5", None, Duration::from_millis(100), &mut |_| {})
        .await;
    assert_eq!(slow, Err(Trouble::Slow));
    server.write("refuse", "root@shop: Permission denied (publickey).\n");
    let refused = host.run("true", None, LOOK_LIMIT, &mut |_| {}).await;
    assert_eq!(refused, Err(Trouble::SignIn));
}

#[cfg(unix)]
#[tokio::test]
async fn only_the_key_the_person_confirmed_is_kept() {
    let server = FakeServer::new();
    let line = format!("[203.0.113.5]:2222 ssh-ed25519 {KEY}");
    server.write("keys", &format!("{line}\n"));
    server.write(
        "misty/server_wizard_known_hosts",
        "[203.0.113.5]:2222 ssh-rsa old\nother ssh-rsa kept\n",
    );
    let host = server.host().await;
    let keys = host.keys().await;
    assert_eq!((keys.len(), keys[0].kind.as_str()), (1, "ED25519"));
    assert!(keys[0].fingerprint.starts_with("SHA256:") && !keys[0].fingerprint.ends_with('='));
    assert!(host.trust("SHA256:another").await.is_err());
    host.trust(&keys[0].fingerprint).await.unwrap();
    assert_eq!(
        server.read("misty/server_wizard_known_hosts"),
        format!("other ssh-rsa kept\n{line}\n")
    );
}

#[test]
fn says_why_ssh_failed() {
    let of = Trouble::from;
    assert_eq!(
        of("@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\nHost key verification failed."),
        Trouble::ChangedKey
    );
    assert_eq!(
        of("No ED25519 host key is known for shop and you have requested strict checking.\nHost key verification failed."),
        Trouble::UnknownKey
    );
    assert_eq!(
        of("ssh: connect to host shop port 22: Connection refused\n"),
        Trouble::Unreachable("ssh: connect to host shop port 22: Connection refused".into())
    );
    for trouble in [
        Trouble::UnknownKey,
        Trouble::ChangedKey,
        Trouble::SignIn,
        Trouble::Slow,
        of(""),
    ] {
        let problem = trouble.problem("root@shop");
        assert!(problem.what.contains("root@shop") && !problem.fix.is_empty());
    }
}

#[test]
fn follows_the_persons_own_ssh_settings() {
    let plain = route("", "ssh://me@Shop.example:2222");
    assert_eq!((plain.port, plain.through), (22, false));
    let set = route(
        "user me\nhostname 10.0.0.7\nport 2200\nuserknownhostsfile /home/me/.ssh/known_hosts /home/me/own\nproxyjump gate\n",
        "shop",
    );
    assert_eq!(
        (set.host.as_str(), set.port, set.through),
        ("10.0.0.7", 2200, true)
    );
    assert_eq!(
        set.known_hosts,
        ["/home/me/.ssh/known_hosts", "/home/me/own"]
    );
    // A folder with a space in its name comes back in pieces that mean nothing.
    let pieces = route(
        "userknownhostsfile /home/my name/.ssh/known_hosts\n",
        "shop",
    );
    assert_eq!(
        pieces.known_hosts,
        ["~/.ssh/known_hosts", "~/.ssh/known_hosts2"]
    );
}

#[test]
fn reads_only_whole_keys() {
    assert!(host_key(&format!("shop ssh-ed25519 {KEY}")).is_some());
    for line in [
        "# shop:22 SSH-2.0",
        "shop ssh-ed25519",
        "shop ssh-ed25519 !!!",
        "shop ssh-dss AAAA",
        "",
    ] {
        assert!(host_key(line).is_none(), "{line}");
    }
}
