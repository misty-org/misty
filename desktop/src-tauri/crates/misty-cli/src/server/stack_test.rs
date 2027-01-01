use std::{
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    thread,
    time::Duration,
};

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::process::CommandSpec;

const SERVER_POLICY: [(&str, &str); 15] = [
    ("MISTY_URL", "cloud.misty.example"),
    ("MISTY_OWNER_EMAIL", "owner@misty.example"),
    ("MISTY_OPEN_SIGNUP", "off"),
    ("MISTY_EMAIL", "off"),
    ("MISTY_SIGNUP_LIMITS", "unlimited"),
    ("MISTY_SPACE_LEVELS", "unlimited"),
    ("MISTY_MIN_APP_VERSION", "0.0.0"),
    ("MISTY_PORT", "8080"),
    ("GOOGLE_CLIENT_ID", "test.apps.googleusercontent.com"),
    ("DB_NAME", "misty"),
    ("DB_USER", "misty_app"),
    ("DB_MIGRATION_USER", "misty"),
    ("MISTY_LIVEKIT_TCP_PORT", "7881"),
    ("MISTY_LIVEKIT_UDP_PORT", "7882"),
    ("MISTY_LIVEKIT_TURN_UDP_PORT", "3478"),
];

struct Stack {
    server: PathBuf,
    project: String,
    work: tempfile::TempDir,
    fake_port: u16,
    host_port: u16,
    fake: Option<Child>,
}

pub fn stack_test(server: &Path) -> Result<()> {
    let mut stack = Stack {
        server: server.to_path_buf(),
        project: std::env::var("MISTY_STACK_TEST_PROJECT")
            .unwrap_or_else(|_| "misty-stacktest".into()),
        work: tempfile::tempdir()?,
        fake_port: free_port()?,
        host_port: free_port()?,
        fake: None,
    };
    let result = stack.run();
    if result.is_err() {
        let _ = stack
            .compose(&[
                "logs",
                "--no-color",
                "--tail",
                "60",
                "setup",
                "migrate",
                "api",
            ])
            .run(&stack.server);
    }
    stack.clean_up();
    result
}

impl Stack {
    fn run(&mut self) -> Result<()> {
        let s3_port = free_port()?;
        let work = self.work.path().to_path_buf();
        let env_dir = work.join("env");
        std::env::set_var("MISTY_ENV_DIR", &env_dir);

        step("build the server's images from this checkout");
        let version = CommandSpec::new("git")
            .args(["rev-parse", "HEAD"])
            .capture(&self.server)
            .map(|head| head.trim().to_owned())
            .unwrap_or_else(|_| "stack-test".into());
        for (image, dockerfile) in [
            (self.api_image(), "Dockerfile"),
            (self.tools_image(), "deploy/setup/Dockerfile"),
        ] {
            CommandSpec::new("docker")
                .args(["build", "--file", dockerfile, "--tag", image.as_str()])
                .args(["--build-arg", &format!("MISTY_SERVER_VERSION={version}")])
                .arg(".")
                .run(&self.server)?;
        }

        step(&format!(
            "test CA and fake Cloudflare on :{} (S3 on :{s3_port})",
            self.fake_port
        ));
        let ca = work.join("ca");
        fs::create_dir_all(&ca)?;
        let openssl = |arguments: &[&str]| CommandSpec::new("openssl").args(arguments).capture(&ca);
        openssl(&[
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=misty-stack-test-ca",
            "-keyout",
            "ca.key",
            "-out",
            "ca.pem",
        ])?;
        openssl(&[
            "req",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-subj",
            "/CN=host.docker.internal",
            "-keyout",
            "tls.key",
            "-out",
            "tls.csr",
        ])?;
        fs::write(ca.join("ext"), "subjectAltName=DNS:host.docker.internal\n")?;
        openssl(&[
            "x509",
            "-req",
            "-days",
            "1",
            "-in",
            "tls.csr",
            "-CA",
            "ca.pem",
            "-CAkey",
            "ca.key",
            "-CAcreateserial",
            "-extfile",
            "ext",
            "-out",
            "tls.pem",
        ])?;
        make_readable(&ca)?;
        let fake_binary = work.join("fake-cloudflare");
        CommandSpec::new("go")
            .args(["build", "-o"])
            .arg(fake_binary.as_os_str())
            .arg("./deploy/setup/fakecloudflare/cmd/fake-cloudflare")
            .run(&self.server)?;
        let log = fs::File::create(work.join("fake.log"))?;
        self.fake = Some(
            std::process::Command::new(&fake_binary)
                .arg("-addr")
                .arg(format!("127.0.0.1:{}", self.fake_port))
                .arg("-tls-addr")
                .arg(format!("127.0.0.1:{s3_port}"))
                .arg("-tls-cert")
                .arg(ca.join("tls.pem"))
                .arg("-tls-key")
                .arg(ca.join("tls.key"))
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()
                .context("could not start the fake Cloudflare API")?,
        );

        fs::create_dir_all(&env_dir)?;
        let fake = format!("http://host.docker.internal:{}", self.fake_port);
        fs::write(
            env_dir.join("cloudflare.env"),
            format!(
                "CLOUDFLARE_API_TOKEN=fake-cloudflare-token\nMISTY_CLOUDFLARE_API_URL={fake}/client/v4\nMISTY_R2_ENDPOINT_URL=https://host.docker.internal:{s3_port}\n"
            ),
        )?;
        fs::write(env_dir.join("oauth.env"), "GOOGLE_CLIENT_SECRET=test\n")?;
        fs::write(
            work.join("override.yml"),
            format!(
                r#"x-test-ca: &test-ca
  environment:
    SSL_CERT_FILE: /run/misty-test/ca.pem
  volumes:
    - {ca}:/run/misty-test:ro
services:
  setup: *test-ca
  migrate: *test-ca
  api: *test-ca
  backups: *test-ca
  cloudflared:
    entrypoint: ["/bin/sh", "-ec", "test -s /run/misty/secrets/cloudflared/token; exec sleep infinity"]
    healthcheck: {{disable: true}}
  livekit:
    ports: !reset []
"#,
                ca = ca.display()
            ),
        )?;

        step("first start");
        self.compose(&["up", "-d"]).run(&self.server)?;
        self.wait_healthy()?;
        let first_state = self.state()?;
        let first = self.secrets_digest()?;
        println!("healthy; {first_state}");

        step("the owner's email can't sign up with a password");
        expect(
            self.register("owner")?,
            "409",
            "MISTY_OWNER_EMAIL registered with a password",
        )?;

        step("the first account registers; the next needs an invitation");
        expect(
            self.register("first")?,
            "201",
            "the first account could not register",
        )?;
        expect(
            self.register("stranger")?,
            "403",
            "a second account registered without an invitation",
        )?;

        step("second start keeps every secret");
        self.compose(&["up", "-d"]).run(&self.server)?;
        self.wait_healthy()?;
        if self.secrets_digest()? != first {
            bail!("FAIL: a second up changed the secrets");
        }
        let state = self.state()?;
        if !state.contains(r#""tunnels":1"#) {
            bail!("FAIL: a second tunnel was made");
        }

        step("a backup reaches the bucket");
        self.compose(&["exec", "-T", "backups", "misty-setup", "backup", "--now"])
            .run(&self.server)?;
        if !self.state()?.contains(r#""objects":1"#) {
            bail!("FAIL: no backup object in the bucket");
        }
        let backups = self
            .compose(&["exec", "-T", "backups", "misty-setup", "backups"])
            .capture(&self.server)?;
        if !backups.contains("dump.age") {
            bail!("FAIL: the backup is not listed");
        }

        step("the backup restores");
        self.compose(&["stop", "api"]).capture(&self.server)?;
        self.compose(&["exec", "-T", "backups", "misty-setup", "restore", "latest"])
            .run(&self.server)?;
        self.compose(&["up", "-d"]).run(&self.server)?;
        self.wait_healthy()?;
        expect(
            self.register("first")?,
            "409",
            "the restored database lost its account",
        )?;

        step("lost secrets over existing data stop the stack");
        self.compose(&["down"]).run(&self.server)?;
        CommandSpec::new("docker")
            .args(["volume", "rm"])
            .arg(format!("{}_secrets", self.project))
            .capture(&self.server)?;
        if self.compose(&["up", "-d"]).succeeds(&self.server) {
            bail!("FAIL: the stack started without its secrets");
        }
        let setup = self
            .compose(&["logs", "--no-color", "setup"])
            .capture(&self.server)
            .unwrap_or_default();
        let Some(refusal) = setup
            .lines()
            .rev()
            .find(|line| line.contains("secrets lost"))
        else {
            bail!("FAIL: setup did not explain the refusal");
        };
        let api = self
            .compose(&["ps", "--status", "running", "-q", "api"])
            .capture(&self.server)?;
        if !api.trim().is_empty() {
            bail!("FAIL: the API started anyway");
        }
        println!("refused: {refusal}");

        step("passed");
        Ok(())
    }

    fn compose(&self, arguments: &[&str]) -> CommandSpec {
        let mut spec = CommandSpec::new("docker");
        for (name, value) in SERVER_POLICY {
            spec = spec.env(name, value);
        }
        spec.env("COMPOSE_DISABLE_ENV_FILE", "1")
            .env("MISTY_HOST_PORT", self.host_port.to_string())
            .env("MISTY_API_IMAGE", self.api_image())
            .env("MISTY_TOOLS_IMAGE", self.tools_image())
            .env_remove("COMPOSE_ENV_FILES")
            .env_remove("MISTY_EMAIL_FROM")
            .args(["compose", "-p", self.project.as_str(), "-f"])
            .arg(self.server.join("compose.yml").as_os_str())
            .arg("-f")
            .arg(self.work.path().join("override.yml").as_os_str())
            .args(arguments)
    }

    fn api_image(&self) -> String {
        format!("{}-api:local", self.project)
    }

    fn tools_image(&self) -> String {
        format!("{}-tools:local", self.project)
    }

    fn wait_healthy(&self) -> Result<()> {
        let url = format!("http://127.0.0.1:{}/health", self.host_port);
        let mut health = String::new();
        retry(
            90,
            || match curl(&["-fsS", &url]) {
                Ok(body) => {
                    health = body;
                    true
                }
                Err(_) => false,
            },
            "the API never answered /health",
        )?;
        if !health.contains(r#""status":"ok""#) {
            bail!("FAIL: health is not ok: {health}");
        }
        Ok(())
    }

    fn state(&self) -> Result<String> {
        curl(&[
            "-fsS",
            &format!("http://127.0.0.1:{}/_state", self.fake_port),
        ])
    }

    fn secrets_digest(&self) -> Result<String> {
        let secrets = self
            .compose(&[
                "run", "--rm", "--no-deps", "-T", "--entrypoint", "sh", "setup", "-c",
                "cat /run/misty/secrets/server.env /run/misty/secrets/postgres/superuser-password /run/misty/secrets/backup/identity",
            ])
            .capture(&self.server)?;
        Ok(format!("{:x}", Sha256::digest(secrets.as_bytes())))
    }

    fn register(&self, name: &str) -> Result<String> {
        curl(&[
            "-s",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            "-X",
            "POST",
            &format!("http://127.0.0.1:{}/v1/register", self.host_port),
            "-H",
            "Content-Type: application/json",
            "-H",
            "X-Misty-CSRF: 1",
            "-H",
            "Origin: tauri://localhost",
            "-d",
            &format!(
                r#"{{"username":"{name}","email":"{name}@misty.example","password":"stack test password"}}"#
            ),
        ])
    }

    fn clean_up(&mut self) {
        let _ = self
            .compose(&["down", "--volumes", "--remove-orphans"])
            .succeeds(&self.server);
        let _ = CommandSpec::new("docker")
            .args(["image", "rm"])
            .arg(self.tools_image())
            .arg(self.api_image())
            .succeeds(&self.server);
        if let Some(mut fake) = self.fake.take() {
            let _ = fake.kill();
            let _ = fake.wait();
        }
    }
}

fn step(name: &str) {
    println!("\n== {name}");
}

fn expect(actual: String, wanted: &str, failure: &str) -> Result<()> {
    if actual.trim() != wanted {
        bail!("FAIL: {failure} (HTTP {})", actual.trim());
    }
    Ok(())
}

fn retry(attempts: u32, mut check: impl FnMut() -> bool, failure: &str) -> Result<()> {
    for _ in 0..attempts {
        if check() {
            return Ok(());
        }
        thread::sleep(Duration::from_secs(2));
    }
    bail!("FAIL: {failure}")
}

fn curl(arguments: &[&str]) -> Result<String> {
    let output = std::process::Command::new("curl")
        .args(arguments)
        .stderr(Stdio::null())
        .output()
        .context("could not start curl")?;
    if !output.status.success() {
        bail!("curl failed");
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn free_port() -> Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

#[cfg(unix)]
fn make_readable(directory: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    for entry in fs::read_dir(directory)? {
        fs::set_permissions(entry?.path(), fs::Permissions::from_mode(0o644))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn make_readable(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Fake;

    fn stack(fake: &Fake) -> Stack {
        Stack {
            server: fake.root.clone(),
            project: "misty-unit".into(),
            work: tempfile::tempdir().unwrap(),
            fake_port: free_port().unwrap(),
            host_port: free_port().unwrap(),
            fake: None,
        }
    }

    #[test]
    fn expectations_and_retries_report_failures() {
        expect("201\n".into(), "201", "registered").unwrap();
        let failure = expect("500".into(), "201", "registered").unwrap_err();
        assert_eq!(failure.to_string(), "FAIL: registered (HTTP 500)");
        let mut tries = 0;
        retry(
            3,
            || {
                tries += 1;
                true
            },
            "never",
        )
        .unwrap();
        assert_eq!(tries, 1);
        assert_eq!(
            retry(0, || true, "gave up").unwrap_err().to_string(),
            "FAIL: gave up"
        );
        assert_ne!(free_port().unwrap(), 0);
        step("unit");
    }

    #[cfg(unix)]
    #[test]
    fn certificates_are_made_readable_to_containers() {
        use std::os::unix::fs::PermissionsExt;
        let fake = Fake::new();
        let key = fake.write("ca/ca.key", "key");
        fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
        make_readable(&fake.path("ca")).unwrap();
        assert_eq!(
            fs::metadata(&key).unwrap().permissions().mode() & 0o777,
            0o644
        );
        assert!(make_readable(&fake.path("missing")).is_err());
    }

    #[test]
    fn the_stack_is_driven_through_its_own_compose_project() {
        let fake = Fake::new();
        let mut stack = stack(&fake);
        let compose = stack.compose(&["ps"]).display();
        assert!(compose.starts_with("docker compose -p misty-unit -f "));
        assert!(compose.ends_with("override.yml ps"));
        assert_eq!(
            stack.secrets_digest().unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        fake.answer("docker-compose--p", "secret\n");
        assert_ne!(
            stack.secrets_digest().unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(stack.register("first").unwrap(), "");
        assert_eq!(stack.state().unwrap(), "");
        assert_eq!(curl(&["-fsS", "http://127.0.0.1:9/"]).unwrap(), "");
        stack.clean_up();
        assert!(fake.called("docker compose -p misty-unit -f"));
        assert!(fake.called("docker image rm misty-unit-tools:local misty-unit-api:local"));
        assert!(fake
            .calls()
            .iter()
            .any(|call| call.contains("cat /run/misty/secrets/server.env")));
    }

    #[test]
    fn cleaning_up_stops_the_fake_cloudflare() {
        let fake = Fake::new();
        let mut stack = stack(&fake);
        stack.fake = Some(
            std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .unwrap(),
        );
        stack.clean_up();
        assert!(stack.fake.is_none());
    }
}
