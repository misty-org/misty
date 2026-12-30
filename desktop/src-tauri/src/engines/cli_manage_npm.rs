//! Finds and installs versions of an agent CLI from npm.

use super::*;

pub(super) fn encode_npm_package(package: &str) -> String {
    package.replace('/', "%2F")
}

pub(super) async fn fetch_npm_versions(
    package: &str,
) -> Result<(Option<String>, Vec<String>), String> {
    let url = format!("https://registry.npmjs.org/{}", encode_npm_package(package));
    let client = support::http_client()?;
    let response = client
        .get(&url)
        .header(
            "Accept",
            "application/vnd.npm.install-v1+json, application/json",
        )
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Couldn't reach the npm registry for {package}: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "npm registry returned HTTP {} for {package}",
            response.status()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Couldn't read npm registry metadata: {e}"))?;
    if bytes.len() > NPM_REGISTRY_MAX_BYTES {
        return Err("npm registry metadata exceeded size limit.".into());
    }
    let doc: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Invalid npm registry JSON for {package}: {e}"))?;
    let latest = doc
        .pointer("/dist-tags/latest")
        .and_then(Value::as_str)
        .and_then(|v| validate_version(v).ok());
    let mut versions: Vec<String> = doc
        .get("versions")
        .and_then(Value::as_object)
        .map(|map| {
            map.keys()
                .filter_map(|v| validate_version(v).ok())
                .filter(|v| v != "latest")
                .collect()
        })
        .unwrap_or_default();
    if let Some(times) = doc.get("time").and_then(Value::as_object) {
        versions.sort_by(|a, b| {
            let ta = times.get(a).and_then(Value::as_str).unwrap_or("");
            let tb = times.get(b).and_then(Value::as_str).unwrap_or("");
            tb.cmp(ta).then_with(|| compare_semver_desc(a, b))
        });
    } else {
        versions.sort_by(|a, b| compare_semver_desc(a, b));
    }
    versions.truncate(MAX_AVAILABLE_VERSIONS);
    if let Some(ref latest_ver) = latest {
        if !versions.contains(latest_ver) {
            versions.insert(0, latest_ver.clone());
        }
    }
    Ok((latest, versions))
}

pub(super) fn spawn_read_capped<R: AsyncRead + Unpin + Send + 'static>(
    pipe: R,
    cap: usize,
) -> tokio::task::JoinHandle<String> {
    tokio::spawn(async move {
        let mut taken = pipe.take((cap + 1) as u64);
        let mut buf = Vec::new();
        let _ = taken.read_to_end(&mut buf).await;
        let _ = tokio::io::copy(&mut taken.into_inner(), &mut tokio::io::sink()).await;
        String::from_utf8_lossy(&buf).into_owned()
    })
}

pub(super) async fn run_npm_install(
    npm_bin: &Path,
    prefix: &Path,
    pkg_spec: &str,
) -> Result<(bool, String), String> {
    let mut cmd = crate::engines::resolve::command_for_binary(&npm_bin.to_string_lossy());
    cmd.args([
        "install",
        "--prefix",
        &prefix.to_string_lossy(),
        "--no-audit",
        "--no-fund",
        "--loglevel=error",
        pkg_spec,
    ]);
    cmd.env("PATH", crate::engines::resolve::cli_search_path());
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.env("npm_config_update_notifier", "false");
    for (k, v) in crate::config::proxy::proxy_env() {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd.kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    crate::engines::hide_console(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Couldn't start npm ({}): {e}", npm_bin.display()))?;
    let pid = child.id();
    #[cfg(windows)]
    let _job = crate::engines::job::assign_kill_on_close(&child);

    let stdout_task = child
        .stdout
        .take()
        .map(|pipe| spawn_read_capped(pipe, CAPTURE_CAP_BYTES));
    let stderr_task = child
        .stderr
        .take()
        .map(|pipe| spawn_read_capped(pipe, CAPTURE_CAP_BYTES));

    let status = match tokio::time::timeout(NPM_INSTALL_TIMEOUT, child.wait()).await {
        Ok(Ok(status)) => status,
        Ok(Err(e)) => return Err(format!("npm install failed: {e}")),
        Err(_) => {
            if let Some(pid) = pid {
                crate::engines::kill_process_group(pid);
            }
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err("CLI installation timed out after 3 minutes.".into());
        }
    };
    #[cfg(unix)]
    if let Some(pid) = pid.filter(|p| *p != 0) {
        crate::engines::kill_process_group(pid);
    }
    let stdout = match stdout_task {
        Some(h) => h.await.unwrap_or_default(),
        None => String::new(),
    };
    let stderr = match stderr_task {
        Some(h) => h.await.unwrap_or_default(),
        None => String::new(),
    };
    let combined = [stderr.trim(), stdout.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Ok((status.success(), combined))
}

pub(super) fn emit_progress<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    window: &str,
    engine: &str,
    phase: &str,
    version: Option<&str>,
    message: &str,
    percent: u8,
) {
    let _ = app.emit_to(
        window,
        PROGRESS_EVENT,
        json!({
            "engine": engine,
            "phase": phase,
            "version": version,
            "message": message,
            "percent": percent,
        }),
    );
}
