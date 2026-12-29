use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        other => other,
    }
}

pub(crate) fn script() -> String {
    let info = serde_json::json!({
        "platform": platform(),
        "arch": std::env::consts::ARCH,
        "version": sysinfo::System::os_version().unwrap_or_default(),
    });
    format!(
        r#"(() => {{
  if (window !== window.top) return;
  Object.defineProperty(window, '__MISTY_PLATFORM__', {{ value: Object.freeze({info}) }});
}})();"#
    )
}

pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("misty-platform")
        .initialization_script(script())
        .build()
}

#[cfg(test)]
mod tests {
    #[test]
    fn publishes_the_platform() {
        let script = super::script();
        assert!(script.contains(&format!("\"platform\":\"{}\"", super::platform())));
        assert!(script.contains(&format!("\"arch\":\"{}\"", std::env::consts::ARCH)));
    }
}
