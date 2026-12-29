use tauri::{
    ipc::Invoke, plugin::Plugin, webview::PageLoadPayload, AppHandle, RunEvent, Runtime, Webview,
    Window,
};
use misty_cef::InitializationScript;
use url::Url;

pub(crate) struct ShellScriptPlugin<P>(pub P);

impl<R: Runtime, P: Plugin<R>> Plugin<R> for ShellScriptPlugin<P> {
    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn initialize(
        &mut self,
        app: &AppHandle<R>,
        config: serde_json::Value,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.0.initialize(app, config)
    }

    fn initialization_script(&self) -> Option<InitializationScript> {
        self.0.initialization_script().map(|mut script| {
            script.script = format!(
                r#"(() => {{
  if (window !== window.top || !/^space-/.test(window.__TAURI_INTERNALS__?.metadata?.currentWebview?.label ?? '')) return;
  {}
}})();"#,
                script.script
            );
            script
        })
    }

    fn window_created(&self, window: Window<R>) {
        self.0.window_created(window);
    }

    fn webview_created(&self, webview: Webview<R>) {
        self.0.webview_created(webview);
    }

    fn on_navigation(&self, webview: &Webview<R>, url: &Url) -> bool {
        self.0.on_navigation(webview, url)
    }

    fn on_page_load(&self, webview: &Webview<R>, payload: &PageLoadPayload<'_>) {
        self.0.on_page_load(webview, payload);
    }

    fn on_event(&self, app: &AppHandle<R>, event: &RunEvent) {
        self.0.on_event(app, event);
    }

    fn cleanup_before_exit(&self, app: &AppHandle<R>) {
        self.0.cleanup_before_exit(app);
    }

    fn run_invoke_handler(&self, invoke: Invoke<R>) -> bool {
        self.0.run_invoke_handler(invoke)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    #[test]
    fn plugin_scripts_preserve_website_apis_and_shell_integrations() {
        let opener = ShellScriptPlugin(tauri_plugin_opener::init::<tauri::DynRuntime>());
        assert_eq!(opener.name(), "opener");
        #[cfg_attr(target_os = "macos", allow(unused_mut))]
        let mut scripts = serde_json::json!({
            "windows": cfg!(windows),
            "opener": opener.initialization_script().unwrap().script,
        });
        #[cfg(not(target_os = "macos"))]
        {
            let notification =
                ShellScriptPlugin(tauri_plugin_notification::init::<tauri::DynRuntime>());
            assert_eq!(notification.name(), "notification");
            scripts["notification"] = notification
                .initialization_script()
                .unwrap()
                .script
                .into();
        }
        let mut child = Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tasks/tauri_shell_plugins.fixture.ts"
            ))
            .stdin(Stdio::piped())
            .spawn()
            .expect("Node is required to verify the injected plugin scripts");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(scripts.to_string().as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
    }
}
