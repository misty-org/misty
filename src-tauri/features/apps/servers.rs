use std::collections::{BTreeMap, HashMap};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};

use super::manifest::valid_id;
use crate::registry::builds::{self as tools, Build};

const READY_WITHIN: Duration = Duration::from_secs(45);
#[cfg(unix)]
const STOP_WITHIN: Duration = Duration::from_secs(5);
const MOST_PACKAGES: usize = 4;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConfigFile {
    pub file: String,
    pub set: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Server {
    pub ports: BTreeMap<String, u16>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub config: Option<ConfigFile>,
    pub ready: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    pub platforms: BTreeMap<String, Build>,
    pub server: Server,
}

impl Package {
    fn build(&self) -> Option<&Build> {
        self.platforms.get(tools::platform()?)
    }

    fn usable(&self) -> bool {
        valid_id(&self.id)
            && !self.server.ports.is_empty()
            && self.server.ports.keys().all(|name| port_name(name))
            && self.server.ports.values().all(|port| *port >= 1024)
            && !self.server.ready.trim().is_empty()
            && self
                .server
                .config
                .as_ref()
                .is_none_or(|config| config_file_name(&config.file))
    }
}

pub type Ports = BTreeMap<String, u16>;

struct Running {
    child: Child,
    ports: Ports,
}

static RUNNING: LazyLock<Mutex<HashMap<String, BTreeMap<String, Running>>>> =
    LazyLock::new(Default::default);
static STARTING: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(Default::default);

fn port_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn config_file_name(name: &str) -> bool {
    name.len() <= 64
        && name.ends_with(".toml")
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

pub fn listed(app_id: &str) -> Vec<Package> {
    crate::registry::current()
        .app(app_id)
        .and_then(|entry| entry.get("packages").cloned())
        .and_then(|value| serde_json::from_value::<Vec<Package>>(value).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(Package::usable)
        .take(MOST_PACKAGES)
        .collect()
}

pub fn download_size(packages: &[Package]) -> u64 {
    packages
        .iter()
        .filter_map(Package::build)
        .map(|build| build.size)
        .sum()
}

fn programs(app_id: &str) -> Result<PathBuf, String> {
    valid_id(app_id)
        .then(|| file_access::paths::misty_shared_dir("app-servers"))
        .flatten()
        .map(|dir| dir.join(app_id))
        .ok_or_else(|| "Misty has no folder for apps' servers.".to_owned())
}

fn data_root(app_id: &str) -> Result<PathBuf, String> {
    valid_id(app_id)
        .then(file_access::paths::misty_home_dir)
        .flatten()
        .map(|home| home.join("app-data").join(app_id))
        .ok_or_else(|| "Misty has no folder for apps' data.".to_owned())
}

fn spec_path(root: &Path, id: &str) -> PathBuf {
    root.join(format!("{id}.json"))
}

fn installed_packages(app_id: &str) -> Vec<(Package, PathBuf)> {
    let Ok(root) = programs(app_id) else {
        return Vec::new();
    };
    let Ok(entries) = file_access::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut found: Vec<(Package, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| file_access::fs::read_to_string(&path).ok())
        .filter_map(|text| serde_json::from_str::<Package>(&text).ok())
        .filter(Package::usable)
        .map(|package| {
            let dir = root.join(&package.id);
            (package, dir)
        })
        .collect();
    found.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    found.truncate(MOST_PACKAGES);
    found
}

pub fn has_servers(app_id: &str) -> bool {
    !installed_packages(app_id).is_empty()
}

pub async fn install(
    app_id: &str,
    packages: &[Package],
    progress: &impl Fn(u64, u64),
) -> Result<(), String> {
    let root = programs(app_id)?;
    file_access::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    let mut done = 0u64;
    for package in packages {
        let build = package
            .build()
            .ok_or_else(|| format!("{} has no build for this computer.", package.name))?;
        let held = tools::installed_in(&root.join(&package.id));
        if !held.is_some_and(|held| held.sha256.eq_ignore_ascii_case(&build.sha256)) {
            stop_package(app_id, &package.id).await;
            let base = done;
            tools::place(
                &root,
                &package.id,
                &package.name,
                &package.version,
                build,
                &|received, _| progress(base + received, 0),
                &|| {},
            )
            .await?;
        }
        done += build.size;
        progress(done, 0);
        let spec = serde_json::to_string(package).map_err(|error| error.to_string())?;
        file_access::fs::write(spec_path(&root, &package.id), spec)
            .map_err(|error| error.to_string())?;
    }
    for (old, dir) in installed_packages(app_id) {
        if packages.iter().any(|package| package.id == old.id) {
            continue;
        }
        stop_package(app_id, &old.id).await;
        let _ = file_access::fs::remove_file(spec_path(&root, &old.id));
        if file_access::fs::exists(&dir) {
            file_access::fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

pub async fn remove(app_id: &str) -> Result<(), String> {
    stop(app_id).await;
    let root = programs(app_id)?;
    if file_access::fs::exists(&root) {
        file_access::fs::remove_dir_all(&root).map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn origin(app_id: &str) -> String {
    if cfg!(windows) {
        format!("http://misty-app.{app_id}.localhost")
    } else {
        format!("misty-app://{app_id}")
    }
}

fn fill(text: &str, data: &Path, ports: &Ports, origin: &str) -> String {
    let mut filled = text
        .replace("{data}", &data.to_string_lossy())
        .replace("{origins}", origin);
    for (name, port) in ports {
        filled = filled.replace(&format!("{{port.{name}}}"), &port.to_string());
    }
    filled
}

fn free(port: u16) -> bool {
    TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).is_ok()
}

fn any_port() -> Option<u16> {
    TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
        .ok()?
        .local_addr()
        .ok()
        .map(|address| address.port())
}

fn ports_path(data_root: &Path, id: &str) -> PathBuf {
    data_root.join(format!("{id}.ports.json"))
}

fn settle(
    package: &Package,
    remembered: &Ports,
    free: impl Fn(u16) -> bool,
) -> Result<Ports, String> {
    let mut given = Ports::new();
    for (name, wanted) in &package.server.ports {
        let taken: Vec<u16> = given.values().copied().collect();
        let usable = |port: &u16| *port >= 1024 && !taken.contains(port) && free(*port);
        let pick = [remembered.get(name).copied(), Some(*wanted)]
            .into_iter()
            .flatten()
            .find(usable)
            .or_else(|| (0..8).find_map(|_| any_port().filter(usable)))
            .ok_or_else(|| format!("No port on this computer is free for {}.", package.name))?;
        given.insert(name.clone(), pick);
    }
    Ok(given)
}

fn write_config(
    data: &Path,
    config: &ConfigFile,
    fill: impl Fn(&str) -> String,
) -> Result<(), String> {
    let path = data.join(&config.file);
    let text = file_access::fs::read_to_string(&path).unwrap_or_default();
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|_| format!("{} isn't TOML Misty can read.", config.file))?;
    for (key, value) in &config.set {
        document[key.as_str()] = toml_edit::value(fill(value));
    }
    file_access::fs::write(&path, document.to_string()).map_err(|error| error.to_string())
}

fn pid_path(data_root: &Path, id: &str) -> PathBuf {
    data_root.join(format!("{id}.pid"))
}

fn end_leftover(data_root: &Path, id: &str, program: &Path) {
    let path = pid_path(data_root, id);
    let Some(pid) = file_access::fs::read_to_string(&path)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
    else {
        return;
    };
    let pid = sysinfo::Pid::from_u32(pid);
    let mut system = sysinfo::System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
    );
    if let Some(process) = system.process(pid) {
        if process.exe() == Some(program) && process.kill() {
            let _ = process.wait();
        }
    }
    let _ = file_access::fs::remove_file(&path);
}

async fn drain(reader: impl AsyncRead + Unpin) {
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(_)) = lines.next_line().await {}
}

async fn start(app_id: &str, package: &Package, dir: &Path) -> Result<Ports, String> {
    let program = tools::program_in(dir).ok_or_else(|| {
        format!(
            "{} isn't on this computer. Get the app again.",
            package.name
        )
    })?;
    let root = data_root(app_id)?;
    let data = root.join(&package.id);
    file_access::fs::create_dir_all(&data).map_err(|error| error.to_string())?;
    end_leftover(&root, &package.id, &program);
    let remembered: Ports = file_access::fs::read_to_string(ports_path(&root, &package.id))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let ports = settle(package, &remembered, free)?;
    if ports != remembered {
        let text = serde_json::to_string(&ports).map_err(|error| error.to_string())?;
        file_access::fs::write(ports_path(&root, &package.id), text)
            .map_err(|error| error.to_string())?;
    }
    let origin = origin(app_id);
    let filled = |text: &str| fill(text, &data, &ports, &origin);
    if let Some(config) = &package.server.config {
        write_config(&data, config, filled)?;
    }
    let mut command = Command::new(&program);
    command
        .args(package.server.args.iter().map(|arg| filled(arg)))
        .envs(
            package
                .server
                .env
                .iter()
                .map(|(name, value)| (name.clone(), filled(value))),
        )
        .current_dir(&data)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command
        .spawn()
        .map_err(|error| format!("{} couldn't start: {error}", package.name))?;
    if let Some(pid) = child.id() {
        let _ = file_access::fs::write(pid_path(&root, &package.id), pid.to_string());
    }
    if let Some(errors) = child.stderr.take() {
        tauri::async_runtime::spawn(drain(errors));
    }
    let output = child
        .stdout
        .take()
        .ok_or_else(|| format!("{} couldn't start.", package.name))?;
    let mut lines = BufReader::new(output).lines();
    let ready = package.server.ready.as_str();
    let waited = tokio::time::timeout(READY_WITHIN, async {
        while let Ok(Some(line)) = lines.next_line().await {
            if line.trim_start().starts_with(ready) {
                return true;
            }
        }
        false
    })
    .await;
    match waited {
        Ok(true) => {}
        Ok(false) => {
            return Err(format!(
                "{} stopped as it started. Its own log is in {}.",
                package.name,
                data.display()
            ))
        }
        Err(_) => return Err(format!("{} didn't start in time.", package.name)),
    }
    tauri::async_runtime::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
    if let Ok(mut running) = RUNNING.lock() {
        running.entry(app_id.to_owned()).or_default().insert(
            package.id.clone(),
            Running {
                child,
                ports: ports.clone(),
            },
        );
    }
    Ok(ports)
}

fn alive(app_id: &str, id: &str) -> Option<Ports> {
    let mut running = RUNNING.lock().ok()?;
    let app = running.get_mut(app_id)?;
    let held = app.get_mut(id)?;
    if matches!(held.child.try_wait(), Ok(None)) {
        return Some(held.ports.clone());
    }
    app.remove(id);
    None
}

pub async fn ensure(app_id: &str) -> Result<BTreeMap<String, Ports>, String> {
    let _one_at_a_time = STARTING.lock().await;
    let mut given = BTreeMap::new();
    for (package, dir) in installed_packages(app_id) {
        let ports = match alive(app_id, &package.id) {
            Some(ports) => ports,
            None => start(app_id, &package, &dir).await?,
        };
        given.insert(package.id, ports);
    }
    Ok(given)
}

pub fn running_ports(app_id: &str) -> Vec<u16> {
    RUNNING
        .lock()
        .ok()
        .and_then(|running| {
            running.get(app_id).map(|app| {
                app.values()
                    .flat_map(|held| held.ports.values().copied())
                    .collect()
            })
        })
        .unwrap_or_default()
}

pub fn addresses(given: &BTreeMap<String, Ports>) -> serde_json::Value {
    serde_json::Value::Object(
        given
            .iter()
            .map(|(id, ports)| {
                let named = ports
                    .iter()
                    .map(|(name, port)| {
                        (
                            name.clone(),
                            serde_json::Value::String(format!("http://127.0.0.1:{port}")),
                        )
                    })
                    .collect();
                (id.clone(), serde_json::Value::Object(named))
            })
            .collect(),
    )
}

async fn end(mut child: Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id().and_then(|pid| i32::try_from(pid).ok()) {
        unsafe { libc::kill(pid, libc::SIGTERM) };
        if tokio::time::timeout(STOP_WITHIN, child.wait())
            .await
            .is_ok()
        {
            return;
        }
    }
    let _ = child.kill().await;
}

fn take(app_id: &str, id: Option<&str>) -> Vec<(String, Child)> {
    let Ok(mut running) = RUNNING.lock() else {
        return Vec::new();
    };
    let Some(app) = running.get_mut(app_id) else {
        return Vec::new();
    };
    let taken: Vec<(String, Running)> = match id {
        Some(id) => app
            .remove(id)
            .map(|held| (id.to_owned(), held))
            .into_iter()
            .collect(),
        None => std::mem::take(app).into_iter().collect(),
    };
    if app.is_empty() {
        running.remove(app_id);
    }
    taken
        .into_iter()
        .map(|(id, held)| (id, held.child))
        .collect()
}

async fn end_all(app_id: &str, children: Vec<(String, Child)>) {
    let root = data_root(app_id).ok();
    for (id, child) in children {
        end(child).await;
        if let Some(root) = &root {
            let _ = file_access::fs::remove_file(pid_path(root, &id));
        }
    }
}

async fn stop_package(app_id: &str, id: &str) {
    end_all(app_id, take(app_id, Some(id))).await;
}

pub async fn stop(app_id: &str) {
    end_all(app_id, take(app_id, None)).await;
}

pub async fn shutdown() {
    let apps: Vec<String> = RUNNING
        .lock()
        .map(|running| running.keys().cloned().collect())
        .unwrap_or_default();
    for app_id in apps {
        stop(&app_id).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(ports: &[(&str, u16)]) -> Package {
        serde_json::from_value(serde_json::json!({
            "id": "tsunagu",
            "name": "Tsunagu",
            "version": "0.8.1",
            "platforms": {},
            "server": {
                "ports": ports.iter().map(|(name, port)| (name.to_string(), *port)).collect::<BTreeMap<_, _>>(),
                "args": ["--data-dir", "{data}"],
                "env": { "TSUNAGU_ADDR": "127.0.0.1:{port.http}" },
                "ready": "TSUNAGU_READY"
            }
        }))
        .unwrap()
    }

    #[test]
    fn a_free_port_is_given_as_asked() {
        let given = settle(&package(&[("http", 6007)]), &Ports::new(), |_| true).unwrap();
        assert_eq!(given.get("http"), Some(&6007));
    }

    #[test]
    fn a_remembered_port_wins_over_the_one_asked_for() {
        let remembered = Ports::from([("http".to_owned(), 51_234)]);
        let given = settle(&package(&[("http", 6007)]), &remembered, |_| true).unwrap();
        assert_eq!(given.get("http"), Some(&51_234));
    }

    #[test]
    fn a_taken_port_is_swapped_for_another() {
        let given = settle(&package(&[("http", 6007)]), &Ports::new(), |port| {
            port != 6007
        })
        .unwrap();
        assert_ne!(given.get("http"), Some(&6007));
        assert!(given.get("http").is_some_and(|port| *port >= 1024));
    }

    #[test]
    fn two_ports_never_share_a_number() {
        let given = settle(&package(&[("a", 7000), ("b", 7000)]), &Ports::new(), |_| {
            true
        })
        .unwrap();
        assert_ne!(given.get("a"), given.get("b"));
    }

    #[test]
    fn placeholders_are_filled_in() {
        let ports = Ports::from([("http".to_owned(), 6100)]);
        let filled = fill(
            "127.0.0.1:{port.http} {data} {origins}",
            Path::new("/data"),
            &ports,
            "misty-app://moku",
        );
        assert_eq!(filled, "127.0.0.1:6100 /data misty-app://moku");
    }

    #[test]
    fn a_package_without_ports_or_with_a_low_one_is_refused() {
        assert!(package(&[("http", 6007)]).usable());
        assert!(!package(&[]).usable());
        assert!(!package(&[("http", 80)]).usable());
        assert!(!package(&[("Http", 6007)]).usable());
    }

    #[test]
    fn a_config_file_stays_in_the_data_folder() {
        assert!(config_file_name("tsunagu.toml"));
        assert!(!config_file_name("../tsunagu.toml"));
        assert!(!config_file_name("tsunagu.json"));
        assert!(!config_file_name(".hidden.toml"));
    }
}
