use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock},
};

use crate::process::CommandSpec;

pub const FAKED: &[&str] = &[
    "docker", "npm", "cargo", "go", "gofmt", "gh", "curl", "ssh", "goose", "dig", "openssl",
    "rustup", "security", "xcrun", "codesign", "spctl", "lipo", "clang-cl", "lld-link", "makensis",
    "certutil", "node", "hdiutil",
];

const SCRIPT: &str = r#"#!/bin/sh
tool=$(basename "$0")
dir=.fake
local=""
for argument in "$@"; do
  case "$argument" in
    http://127.0.0.1:*) local="$local url" ;;
    --config) local="$local config" ;;
  esac
done
if [ "$tool" = curl ] && [ ! -d "$dir" ] && [ "$local" = " config url" ]; then
  self=$(cd "$(dirname "$0")" && pwd)
  PATH=$(printf '%s' "$PATH" | tr ':' '\n' | grep -vx "$self" | paste -sd: -)
  exec curl "$@"
fi
if [ -d "$dir" ]; then
  printf '%s\n' "$tool $*" >> "$dir/calls"
fi
if [ -f "$dir/$tool.in" ]; then
  cat > "$dir/$tool.in"
fi
case " $* " in
  *" -T "*|*"tar -x"*) cat > /dev/null ;;
esac
previous=""
for argument in "$@"; do
  if [ "$previous" = "--metadata-file" ]; then
    if [ -f "$dir/metadata.json" ]; then
      cp "$dir/metadata.json" "$argument"
    else
      printf '{"containerimage.digest":"sha256:%s"}' "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee" > "$argument"
    fi
  fi
  if [ "$tool" = hdiutil ] && [ "$previous" = "-o" ]; then
    printf 'packed' > "$argument"
  fi
  previous=$argument
done
for key in "$tool-$1-$2" "$tool-$1" "$tool"; do
  if [ -f "$dir/$key.out" ]; then
    cat "$dir/$key.out"
    break
  fi
done
if [ ! -f "$dir/$tool-$1.out" ] && [ "$tool $1" = "docker port" ]; then
  echo "127.0.0.1:55432"
fi
for key in "$tool-$1-$2" "$tool-$1" "$tool"; do
  if [ -f "$dir/$key.exit" ]; then
    exit "$(cat "$dir/$key.exit")"
  fi
done
exit 0
"#;

static TOOLS: OnceLock<PathBuf> = OnceLock::new();
static ENV: Mutex<()> = Mutex::new(());

extern "C" fn remove_tools() {
    if let Some(folder) = TOOLS.get() {
        let _ = fs::remove_dir_all(folder);
    }
}

pub fn fake_tools() -> &'static Path {
    TOOLS.get_or_init(|| {
        let folder = std::env::temp_dir().join(format!("misty-cli-fakes-{}", std::process::id()));
        let bin = folder.join("bin");
        fs::create_dir_all(&bin).unwrap();
        for tool in FAKED {
            let path = bin.join(tool);
            fs::write(&path, SCRIPT).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let env_dir = folder.join("server-env");
        fs::create_dir_all(&env_dir).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![bin.clone()];
        paths.extend(std::env::split_paths(&path));
        let _guard = env_lock();
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
        std::env::set_var("MISTY_ENV_DIR", &env_dir);
        unsafe { libc::atexit(remove_tools) };
        folder
    })
}

pub fn server_env() -> PathBuf {
    fake_tools().join("server-env")
}

pub fn env_lock() -> MutexGuard<'static, ()> {
    ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn keeping_env<T>(names: &[&str], run: impl FnOnce() -> T) -> T {
    fake_tools();
    let _guard = env_lock();
    let saved: Vec<_> = names.iter().map(std::env::var_os).collect();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    for (name, value) in names.iter().zip(saved) {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure))
}

pub const SERVER_TEST_ENV: &[&str] = &[
    "DB_HOST",
    "DB_PORT",
    "DB_USER",
    "DB_PASSWORD",
    "DB_NAME",
    "DB_SSLMODE",
    "TEST_DB_HOST",
    "TEST_DB_PORT",
    "TEST_DB_USER",
    "TEST_DB_PASSWORD",
    "TEST_DB_NAME",
    "TEST_DB_SSLMODE",
    "MISTY_ENVIRONMENT",
];

pub struct Fake {
    pub root: PathBuf,
    _directory: Option<tempfile::TempDir>,
}

impl Fake {
    pub fn new() -> Self {
        fake_tools();
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        fs::create_dir_all(root.join(".fake")).unwrap();
        Self {
            root,
            _directory: Some(directory),
        }
    }

    pub fn at(root: &Path) -> Self {
        fake_tools();
        fs::create_dir_all(root.join(".fake")).unwrap();
        Self {
            root: root.to_path_buf(),
            _directory: None,
        }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    pub fn answer(&self, key: &str, output: &str) {
        fs::write(self.root.join(".fake").join(format!("{key}.out")), output).unwrap();
    }

    pub fn fail(&self, key: &str, code: i32) {
        fs::write(
            self.root.join(".fake").join(format!("{key}.exit")),
            code.to_string(),
        )
        .unwrap();
    }

    /// Keeps what the tool is sent on standard input, for `input`.
    pub fn keep_input(&self, tool: &str) {
        fs::write(self.root.join(".fake").join(format!("{tool}.in")), "").unwrap();
    }

    pub fn input(&self, tool: &str) -> String {
        fs::read_to_string(self.root.join(".fake").join(format!("{tool}.in"))).unwrap()
    }

    pub fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.root.join(".fake/calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    pub fn called(&self, prefix: &str) -> bool {
        self.calls().iter().any(|call| call.starts_with(prefix))
    }

    pub fn git(&self, arguments: &[&str]) -> String {
        git_in(&self.root, arguments)
    }
}

pub fn git_in(root: &Path, arguments: &[&str]) -> String {
    CommandSpec::new("git")
        .args(arguments)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .capture(root)
        .unwrap()
}

pub fn init_repo(root: &Path) {
    git_in(root, &["init", "-q", "-b", "main"]);
    git_in(root, &["config", "user.name", "Test"]);
    git_in(root, &["config", "user.email", "test@example.invalid"]);
    git_in(root, &["config", "commit.gpgsign", "false"]);
    git_in(root, &["config", "core.hooksPath", "/dev/null"]);
    let exclude = root.join(".git/info/exclude");
    fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    fs::write(exclude, ".fake/\n").unwrap();
}

pub fn commit_all(root: &Path, message: &str) {
    git_in(root, &["add", "-A"]);
    git_in(root, &["commit", "-qm", message]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fakes_log_answer_and_fail_in_their_folder() {
        let fake = Fake::new();
        fake.answer("docker-compose-config", "one\n");
        fake.fail("npm-run", 3);
        let output = CommandSpec::new("docker")
            .args(["compose", "config", "--images"])
            .capture(&fake.root)
            .unwrap();
        assert_eq!(output, "one\n");
        assert_eq!(
            CommandSpec::new("npm")
                .args(["run", "lint"])
                .exit_code(&fake.root)
                .unwrap(),
            3
        );
        assert_eq!(
            CommandSpec::new("docker")
                .args(["port", "x"])
                .capture(&fake.root)
                .unwrap()
                .trim(),
            "127.0.0.1:55432"
        );
        assert!(fake.called("docker compose config --images"));
        assert_eq!(fake.calls().len(), 3);
    }
}
